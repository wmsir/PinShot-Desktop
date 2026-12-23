//! Loopback-only (`127.0.0.1:<ephemeral_port>`) HTTP/1.1 streaming proxy for PinShot Universal Media Player.
//!
//! Serves:
//! - `/s/<token>/direct/<ticket_id>`    : Zero-copy async HTTP 206 Range streaming for browser-native video/audio
//! - `/s/<token>/transcode/<ticket_id>` : Real-time FFmpeg fMP4 / FLAC streaming for MKV/RMVB/AVI/FLV/TS/HEVC/DTS/APE/WMA/DSD
//! - `/s/<token>/remote/<ticket_id>`    : Authenticated WebDAV / Emby / Jellyfin / Cloud Range proxy (secrets stay in Rust)
//! - `/s/<token>/frame/<ticket_id>`     : Fast JPEG frame extraction (`?ms=...&w=...`) for timeline hover & frame stepping
//! - `/s/<token>/font/<font_id>`        : External `.ttf/.otf/.woff2` font delivery with CORS for `FontFace` ASS/SRT rendering
//! - `/s/<token>/art/<art_id>`          : Cached local poster/backdrop/embedded album artwork delivery

use pinshot_core::{
    lowercase_extension, mime_type_for_media_extension, parse_byte_range, PlaybackStrategy,
};
use pinshot_media::build_live_stream_ffmpeg_args;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command as TokioCommand;
use tokio::sync::Semaphore;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_FONT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_ART_BYTES: usize = 16 * 1024 * 1024;
const MAX_TICKETS: usize = 512;
const MAX_FONTS: usize = 256;
const MAX_ARTS: usize = 4096;
const MAX_CONCURRENT_CONNECTIONS: usize = 64;
const MAX_CONCURRENT_TRANSCODES: usize = 3;
const SOCKET_WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_COVER_CACHE_ENTRIES: usize = 16;
const MAX_COVER_CACHE_TOTAL_BYTES: usize = 6 * 1024 * 1024;
const CSP_SANDBOX_HDR: &str = "Content-Security-Policy: default-src 'none'; sandbox\r\n";
const CSP_MEDIA_HDR: &str = "Content-Security-Policy: default-src 'none'; media-src 'self'\r\n";

fn fnv1a_64_pair(a: &[u8], b: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in a.iter().chain(std::iter::once(&0xff)).chain(b.iter()) {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn local_file_fingerprint(path: &std::path::Path) -> (u64, u128) {
    match std::fs::metadata(path) {
        Ok(m) => {
            let len = m.len();
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            (len, mtime)
        }
        Err(_) => (0, 0),
    }
}

fn deterministic_font_id(path: &std::path::Path) -> String {
    let (len, mtime) = local_file_fingerprint(path);
    let stamp = format!("{len}:{mtime}");
    let h = fnv1a_64_pair(path.to_string_lossy().as_bytes(), stamp.as_bytes());
    format!("fnt_{h:016x}")
}

fn deterministic_art_id(target: &ArtAssetTarget) -> String {
    match target {
        ArtAssetTarget::LocalImage(p) => {
            let (len, mtime) = local_file_fingerprint(p);
            let stamp = format!("loc:{len}:{mtime}");
            let h = fnv1a_64_pair(p.to_string_lossy().as_bytes(), stamp.as_bytes());
            format!("art_{h:016x}")
        }
        ArtAssetTarget::EmbeddedAudioCover(p) => {
            let (len, mtime) = local_file_fingerprint(p);
            let stamp = format!("cov:{len}:{mtime}");
            let h = fnv1a_64_pair(p.to_string_lossy().as_bytes(), stamp.as_bytes());
            format!("art_{h:016x}")
        }
        ArtAssetTarget::RemoteImage { url, auth_header } => {
            let auth_tag = auth_header.as_ref().map(|(k, _)| k.as_str()).unwrap_or("");
            let h = fnv1a_64_pair(url.as_bytes(), auth_tag.as_bytes());
            format!("art_{h:016x}")
        }
    }
}

async fn write_all_timeout(stream: &mut TcpStream, data: &[u8]) -> Result<(), String> {
    match tokio::time::timeout(SOCKET_WRITE_TIMEOUT, stream.write_all(data)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("socket write timed out".to_string()),
    }
}

fn constant_time_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_safe_http_content_range(val: &str) -> bool {
    let trimmed = val.trim();
    if trimmed.len() > 128 || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return false;
    }
    let Some(rest) = trimmed.strip_prefix("bytes ") else {
        return false;
    };
    let Some((range_part, total_part)) = rest.split_once('/') else {
        return false;
    };
    let total_ok = total_part == "*"
        || (!total_part.is_empty() && total_part.bytes().all(|b| b.is_ascii_digit()));
    if !total_ok {
        return false;
    }
    if range_part == "*" {
        return true;
    }
    let Some((start, end)) = range_part.split_once('-') else {
        return false;
    };
    !start.is_empty()
        && !end.is_empty()
        && start.bytes().all(|b| b.is_ascii_digit())
        && end.bytes().all(|b| b.is_ascii_digit())
}

fn is_safe_client_range_header(val: &str) -> bool {
    let trimmed = val.trim();
    if trimmed.len() > 96 || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return false;
    }
    let Some(spec) = trimmed.strip_prefix("bytes=") else {
        return false;
    };
    if spec.is_empty() {
        return false;
    }
    spec.split(',').all(|part| {
        let seg = part.trim();
        let Some((start, end)) = seg.split_once('-') else {
            return false;
        };
        if start.is_empty() && end.is_empty() {
            return false;
        }
        start.bytes().all(|b| b.is_ascii_digit()) && end.bytes().all(|b| b.is_ascii_digit())
    })
}

#[derive(Debug, Clone)]
pub enum StreamTicketTarget {
    LocalFile {
        path: PathBuf,
        extension: String,
        is_audio_only: bool,
        strategy: PlaybackStrategy,
    },
    RemoteHttp {
        url: String,
        extension: String,
        is_audio_only: bool,
        strategy: PlaybackStrategy,
        auth_header: Option<(String, String)>,
    },
}

#[derive(Debug, Clone)]
pub enum ArtAssetTarget {
    LocalImage(PathBuf),
    EmbeddedAudioCover(PathBuf),
    RemoteImage {
        url: String,
        auth_header: Option<(String, String)>,
    },
}

pub struct MediaStreamRegistry {
    tickets: HashMap<String, StreamTicketTarget>,
    ticket_order: VecDeque<String>,
    fonts: HashMap<String, PathBuf>,
    font_order: VecDeque<String>,
    arts: HashMap<String, ArtAssetTarget>,
    art_order: VecDeque<String>,
    cover_cache: HashMap<String, Vec<u8>>,
    cover_cache_order: VecDeque<String>,
    cover_cache_bytes: usize,
    ffmpeg_bin: Option<PathBuf>,
}

impl MediaStreamRegistry {
    fn new() -> Self {
        Self {
            tickets: HashMap::new(),
            ticket_order: VecDeque::new(),
            fonts: HashMap::new(),
            font_order: VecDeque::new(),
            arts: HashMap::new(),
            art_order: VecDeque::new(),
            cover_cache: HashMap::new(),
            cover_cache_order: VecDeque::new(),
            cover_cache_bytes: 0,
            ffmpeg_bin: None,
        }
    }

    fn insert_cover_cache(&mut self, key: String, bytes: Vec<u8>) {
        if bytes.len() > MAX_COVER_CACHE_TOTAL_BYTES / 2 {
            return;
        }
        if let Some(prev) = self.cover_cache.remove(&key) {
            self.cover_cache_bytes = self.cover_cache_bytes.saturating_sub(prev.len());
            self.cover_cache_order.retain(|k| k != &key);
        }
        while self.cover_cache.len() >= MAX_COVER_CACHE_ENTRIES
            || self.cover_cache_bytes.saturating_add(bytes.len()) > MAX_COVER_CACHE_TOTAL_BYTES
        {
            let Some(old_k) = self.cover_cache_order.pop_front() else {
                break;
            };
            if let Some(old_v) = self.cover_cache.remove(&old_k) {
                self.cover_cache_bytes = self.cover_cache_bytes.saturating_sub(old_v.len());
            }
        }
        self.cover_cache_bytes = self.cover_cache_bytes.saturating_add(bytes.len());
        self.cover_cache.insert(key.clone(), bytes);
        self.cover_cache_order.push_back(key);
    }
}

pub struct MediaStreamServer {
    token: String,
    port: OnceLock<u16>,
    registry: Arc<Mutex<MediaStreamRegistry>>,
    http_client: reqwest::Client,
    ffmpeg_semaphore: Arc<Semaphore>,
    transcode_semaphore: Arc<Semaphore>,
    conn_semaphore: Arc<Semaphore>,
}

/// Checks whether an `Origin` header belongs to PinShot's own Tauri WebView.
fn is_allowed_media_origin(origin: &str) -> bool {
    if origin.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return false;
    }
    if matches!(
        origin,
        "tauri://localhost" | "https://tauri.localhost" | "http://tauri.localhost"
    ) {
        return true;
    }
    if cfg!(debug_assertions) {
        if let Ok(parsed) = reqwest::Url::parse(origin) {
            return parsed.scheme() == "http"
                && matches!(parsed.host_str(), Some("localhost") | Some("127.0.0.1"))
                && parsed.path() == "/"
                && parsed.query().is_none()
                && parsed.fragment().is_none()
                && parsed.username().is_empty();
        }
    }
    false
}

fn cors_headers_for_origin(origin: Option<&str>) -> String {
    match origin {
        Some(o) if is_allowed_media_origin(o) => format!(
            "Access-Control-Allow-Origin: {o}\r\nVary: Origin\r\nX-Content-Type-Options: nosniff\r\n"
        ),
        _ => "Vary: Origin\r\nX-Content-Type-Options: nosniff\r\n".to_string(),
    }
}

/// Sanitizes upstream MIME types so `serve_remote` never reflects active document types
/// (`text/html`, `image/svg+xml`, `application/javascript`, etc.) inside the loopback origin.
fn sanitize_media_mime(raw: Option<&str>, extension: &str) -> String {
    if let Some(ct) = raw {
        let base = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        if base.starts_with("video/")
            || base.starts_with("audio/")
            || base == "application/octet-stream"
            || base == "application/vnd.apple.mpegurl"
            || base == "application/x-mpegurl"
            || matches!(
                base.as_str(),
                "image/jpeg" | "image/png" | "image/webp" | "image/gif" | "image/avif"
            )
        {
            return base;
        }
    }
    mime_type_for_media_extension(extension).to_string()
}

/// Builds a same-origin-safe redirect policy that blocks cross-origin redirects so custom
/// authentication headers (`X-Emby-Token`, `Authorization`) can never leak across hosts or
/// downgrade from HTTPS to HTTP.
pub fn build_safe_media_http_client(read_timeout_secs: u64) -> reqwest::Client {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.stop();
        }
        let next = attempt.url();
        if !matches!(next.scheme(), "http" | "https") {
            return attempt.stop();
        }
        if let Some(prev) = attempt.previous().last() {
            let same_origin = prev.scheme() == next.scheme()
                && prev.host_str() == next.host_str()
                && prev.port_or_known_default() == next.port_or_known_default();
            if !same_origin {
                return attempt.stop();
            }
        }
        attempt.follow()
    });
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(read_timeout_secs))
        .redirect(policy)
        .build()
        .unwrap_or_else(|_| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(read_timeout_secs.max(30)))
                .build()
                .expect("failed to build fallback safe media HTTP client")
        })
}

impl MediaStreamServer {
    pub fn new() -> Arc<Self> {
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        // Use connect_timeout + idle read_timeout (NOT total .timeout()) so long movies
        // streamed over open-ended Range requests are never severed at 60 seconds.
        let http_client = build_safe_media_http_client(30);
        Arc::new(Self {
            token,
            port: OnceLock::new(),
            registry: Arc::new(Mutex::new(MediaStreamRegistry::new())),
            http_client,
            ffmpeg_semaphore: Arc::new(Semaphore::new(3)),
            transcode_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_TRANSCODES)),
            conn_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_CONNECTIONS)),
        })
    }

    /// Starts the loopback HTTP listener once on an ephemeral port.
    pub async fn ensure_started(self: &Arc<Self>) -> Result<u16, String> {
        if let Some(p) = self.port.get() {
            return Ok(*p);
        }
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| format!("绑定本地媒体流代理端口失败: {e}"))?;
        let local_port = listener
            .local_addr()
            .map_err(|e| format!("获取本地媒体流端口失败: {e}"))?
            .port();
        if self.port.set(local_port).is_err() {
            return Ok(*self.port.get().unwrap_or(&local_port));
        }

        let server = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((socket, _addr)) => {
                        let srv = Arc::clone(&server);
                        tauri::async_runtime::spawn(async move {
                            let Ok(Ok(permit)) = tokio::time::timeout(
                                Duration::from_secs(3),
                                srv.conn_semaphore.clone().acquire_owned(),
                            )
                            .await
                            else {
                                drop(socket);
                                return;
                            };
                            let _guard = permit;
                            let _ = srv.handle_connection(socket).await;
                        });
                    }
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
        });
        Ok(local_port)
    }

    pub fn update_ffmpeg_binary(&self, bin: Option<PathBuf>) {
        if let Ok(mut reg) = self.registry.lock() {
            reg.ffmpeg_bin = bin;
        }
    }

    pub fn base_url(&self) -> Option<String> {
        self.port
            .get()
            .map(|p| format!("http://127.0.0.1:{p}/s/{}", self.token))
    }

    /// Returns the authenticated loopback proxy URL for a remote ticket so FFmpeg/FFprobe can
    /// read remote media without exposing NAS/Emby credentials on child process `argv`.
    pub fn internal_remote_proxy_url(&self, ticket_id: &str) -> Option<String> {
        self.base_url().map(|b| format!("{b}/remote/{ticket_id}"))
    }

    pub fn register_ticket(&self, target: StreamTicketTarget) -> String {
        let id = format!("mt_{}", uuid::Uuid::new_v4().simple());
        if let Ok(mut reg) = self.registry.lock() {
            while reg.tickets.len() >= MAX_TICKETS {
                if let Some(old) = reg.ticket_order.pop_front() {
                    reg.tickets.remove(&old);
                } else {
                    break;
                }
            }
            reg.tickets.insert(id.clone(), target);
            reg.ticket_order.push_back(id.clone());
        }
        id
    }

    pub fn register_font(&self, path: PathBuf) -> String {
        let id = deterministic_font_id(&path);
        if let Ok(mut reg) = self.registry.lock() {
            if reg.fonts.contains_key(&id) {
                reg.font_order.retain(|k| k != &id);
                reg.font_order.push_back(id.clone());
                return id;
            }
            while reg.fonts.len() >= MAX_FONTS {
                if let Some(old) = reg.font_order.pop_front() {
                    reg.fonts.remove(&old);
                } else {
                    break;
                }
            }
            reg.fonts.insert(id.clone(), path);
            reg.font_order.push_back(id.clone());
        }
        id
    }

    pub fn register_art(&self, target: ArtAssetTarget) -> String {
        let id = deterministic_art_id(&target);
        if let Ok(mut reg) = self.registry.lock() {
            if reg.arts.contains_key(&id) {
                reg.arts.insert(id.clone(), target);
                reg.art_order.retain(|k| k != &id);
                reg.art_order.push_back(id.clone());
                return id;
            }
            while reg.arts.len() >= MAX_ARTS {
                if let Some(old) = reg.art_order.pop_front() {
                    reg.arts.remove(&old);
                } else {
                    break;
                }
            }
            reg.arts.insert(id.clone(), target);
            reg.art_order.push_back(id.clone());
        }
        id
    }

    pub fn get_ticket(&self, id: &str) -> Option<StreamTicketTarget> {
        self.registry
            .lock()
            .ok()
            .and_then(|reg| reg.tickets.get(id).cloned())
    }

    async fn handle_connection(self: Arc<Self>, mut stream: TcpStream) -> Result<(), String> {
        let mut req_buf = Vec::with_capacity(2048);
        let mut tmp = [0u8; 2048];
        let mut found_end = false;
        let read_res = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let n = stream.read(&mut tmp).await.map_err(|e| e.to_string())?;
                if n == 0 {
                    return Ok::<bool, String>(false);
                }
                req_buf.extend_from_slice(&tmp[..n]);
                if req_buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    found_end = true;
                    return Ok(true);
                }
                if req_buf.len() >= MAX_HEADER_BYTES {
                    return Ok(true);
                }
            }
        })
        .await;

        match read_res {
            Ok(Ok(true)) => {}
            Ok(Ok(false)) => return Ok(()),
            Ok(Err(e)) => return Err(e),
            Err(_) => {
                write_simple_error(&mut stream, 408, "Request Timeout", None).await;
                return Ok(());
            }
        }
        if !found_end {
            write_simple_error(&mut stream, 431, "Request Header Fields Too Large", None).await;
            return Ok(());
        }

        let header_str = String::from_utf8_lossy(&req_buf);
        let mut lines = header_str.lines();
        let request_line = lines.next().unwrap_or("");
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("GET");
        let full_target = parts.next().unwrap_or("/");

        let mut range_header: Option<String> = None;
        let mut origin_header: Option<String> = None;
        let mut host_header: Option<String> = None;
        let mut if_none_match_header: Option<String> = None;
        for line in lines {
            if line.is_empty() {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                let kl = k.trim();
                if kl.eq_ignore_ascii_case("range") {
                    range_header = Some(v.trim().to_string());
                } else if kl.eq_ignore_ascii_case("origin") {
                    origin_header = Some(v.trim().to_string());
                } else if kl.eq_ignore_ascii_case("host") {
                    host_header = Some(v.trim().to_string());
                } else if kl.eq_ignore_ascii_case("if-none-match") {
                    if_none_match_header = Some(v.trim().to_string());
                }
            }
        }
        let origin_ref = origin_header.as_deref();
        if let Some(bound_port) = self.port.get() {
            let expected_host = format!("127.0.0.1:{bound_port}");
            let host_ok = host_header
                .as_deref()
                .is_some_and(|h| h.eq_ignore_ascii_case(&expected_host));
            if !host_ok {
                write_simple_error(&mut stream, 403, "Forbidden Host", origin_ref).await;
                return Ok(());
            }
        }
        let cors_hdrs = cors_headers_for_origin(origin_ref);

        if method == "OPTIONS" {
            let resp = format!(
                "HTTP/1.1 204 No Content\r\n{cors_hdrs}Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range, Content-Type\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            return Ok(());
        }
        if method != "GET" && method != "HEAD" {
            write_simple_error(&mut stream, 405, "Method Not Allowed", origin_ref).await;
            return Ok(());
        }
        let is_head = method == "HEAD";

        let (path_only, query_str) = full_target.split_once('?').unwrap_or((full_target, ""));
        let Some(after_s) = path_only.strip_prefix("/s/") else {
            write_simple_error(&mut stream, 403, "Forbidden", origin_ref).await;
            return Ok(());
        };
        let Some((provided_token, rest)) = after_s.split_once('/') else {
            write_simple_error(&mut stream, 403, "Forbidden", origin_ref).await;
            return Ok(());
        };
        if !constant_time_eq_bytes(provided_token.as_bytes(), self.token.as_bytes()) {
            write_simple_error(&mut stream, 403, "Forbidden", origin_ref).await;
            return Ok(());
        }
        let Some((route, id)) = rest.split_once('/') else {
            write_simple_error(&mut stream, 404, "Not Found", origin_ref).await;
            return Ok(());
        };

        let query = parse_query_params(query_str);
        match route {
            "direct" => {
                self.serve_direct(&mut stream, id, range_header.as_deref(), is_head, origin_ref)
                    .await
            }
            "transcode" => {
                self.serve_transcode(&mut stream, id, &query, is_head, origin_ref)
                    .await
            }
            "remote" => {
                self.serve_remote(&mut stream, id, range_header.as_deref(), is_head, origin_ref)
                    .await
            }
            "frame" => self.serve_frame(&mut stream, id, &query, origin_ref).await,
            "font" => {
                self.serve_font(
                    &mut stream,
                    id,
                    is_head,
                    origin_ref,
                    if_none_match_header.as_deref(),
                )
                .await
            }
            "art" => {
                self.serve_art(
                    &mut stream,
                    id,
                    is_head,
                    origin_ref,
                    if_none_match_header.as_deref(),
                )
                .await
            }
            _ => {
                write_simple_error(&mut stream, 404, "Unknown Route", origin_ref).await;
                Ok(())
            }
        }
    }

    async fn serve_direct(
        &self,
        stream: &mut TcpStream,
        ticket_id: &str,
        range_header: Option<&str>,
        is_head: bool,
        origin: Option<&str>,
    ) -> Result<(), String> {
        let target = self
            .registry
            .lock()
            .ok()
            .and_then(|r| r.tickets.get(ticket_id).cloned());
        let Some(StreamTicketTarget::LocalFile { path, extension, .. }) = target else {
            write_simple_error(stream, 404, "Media Ticket Not Found", origin).await;
            return Ok(());
        };

        let meta = match tokio::fs::metadata(&path).await {
            Ok(m) if m.is_file() => m,
            _ => {
                write_simple_error(stream, 404, "Media File Missing", origin).await;
                return Ok(());
            }
        };
        let total = meta.len();
        let mime = mime_type_for_media_extension(&extension);
        let cors = cors_headers_for_origin(origin);

        let (status_line, start, end, content_range_hdr) = if let Some(rh) = range_header {
            match parse_byte_range(rh, total) {
                Ok(r) => (
                    "HTTP/1.1 206 Partial Content",
                    r.start,
                    r.end,
                    Some(format!("Content-Range: bytes {}-{}/{}\r\n", r.start, r.end, total)),
                ),
                Err(_) => {
                    let hdr = format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\n{cors}Connection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(hdr.as_bytes()).await;
                    return Ok(());
                }
            }
        } else {
            ("HTTP/1.1 200 OK", 0, total.saturating_sub(1), None)
        };

        let content_len = if total == 0 { 0 } else { end.saturating_sub(start) + 1 };
        let mut headers = format!(
            "{status_line}\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {content_len}\r\n{cors}{CSP_MEDIA_HDR}Cache-Control: no-store\r\nConnection: close\r\n"
        );
        if let Some(cr) = content_range_hdr {
            headers.push_str(&cr);
        }
        headers.push_str("\r\n");
        write_all_timeout(stream, headers.as_bytes()).await?;
        if is_head || content_len == 0 {
            return Ok(());
        }

        let mut file = tokio::fs::File::open(&path)
            .await
            .map_err(|e| e.to_string())?;
        if start > 0 {
            file.seek(std::io::SeekFrom::Start(start))
                .await
                .map_err(|e| e.to_string())?;
        }

        let mut remaining = content_len;
        let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
        while remaining > 0 {
            let to_read = (remaining as usize).min(buf.len());
            let n = file.read(&mut buf[..to_read]).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            if write_all_timeout(stream, &buf[..n]).await.is_err() {
                break;
            }
            remaining -= n as u64;
        }
        Ok(())
    }

    async fn serve_transcode(
        &self,
        stream: &mut TcpStream,
        ticket_id: &str,
        query: &HashMap<String, String>,
        is_head: bool,
        origin: Option<&str>,
    ) -> Result<(), String> {
        let (target, ffmpeg_bin) = {
            let Ok(reg) = self.registry.lock() else {
                write_simple_error(stream, 500, "Registry Lock Error", origin).await;
                return Ok(());
            };
            (reg.tickets.get(ticket_id).cloned(), reg.ffmpeg_bin.clone())
        };
        let Some(target) = target else {
            write_simple_error(stream, 404, "Ticket Not Found", origin).await;
            return Ok(());
        };
        let Some(ff) = ffmpeg_bin else {
            write_simple_error(stream, 503, "FFmpeg Plugin Not Installed", origin).await;
            return Ok(());
        };

        let start_sec = query
            .get("t")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0);
        let audio_idx = query
            .get("audio")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0);

        // For remote sources, feed FFmpeg through our local authenticated `/remote/<ticket_id>`
        // proxy so credentials NEVER appear on the child process command line (`argv`).
        let (source_input, is_audio_only, strategy, extra_headers) = match target {
            StreamTicketTarget::LocalFile {
                path,
                is_audio_only,
                strategy,
                ..
            } => (
                path.to_string_lossy().into_owned(),
                is_audio_only,
                strategy,
                None,
            ),
            StreamTicketTarget::RemoteHttp {
                url,
                is_audio_only,
                strategy,
                auth_header,
                ..
            } => {
                if let Some(proxy_url) = self.internal_remote_proxy_url(ticket_id) {
                    (proxy_url, is_audio_only, strategy, None)
                } else {
                    let hdr = auth_header.map(|(k, v)| format!("{k}: {v}\r\n"));
                    (url, is_audio_only, strategy, hdr)
                }
            }
        };

        let mime = if is_audio_only {
            "audio/flac"
        } else {
            "video/mp4"
        };
        let cors = cors_headers_for_origin(origin);
        if is_head {
            let resp_hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nTransfer-Encoding: chunked\r\n{cors}Cache-Control: no-store\r\nConnection: close\r\n\r\n0\r\n\r\n"
            );
            let _ = stream.write_all(resp_hdr.as_bytes()).await;
            return Ok(());
        }

        let Ok(_transcode_permit) = self.transcode_semaphore.clone().acquire_owned().await else {
            write_simple_error(stream, 503, "Transcode Busy", origin).await;
            return Ok(());
        };

        let args = build_live_stream_ffmpeg_args(
            &source_input,
            strategy,
            is_audio_only,
            start_sec,
            audio_idx,
            extra_headers.as_deref(),
        );

        let mut cmd = TokioCommand::new(ff);
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);

        // Spawn FFmpeg BEFORE committing HTTP 200 OK so spawn errors return a clean 502.
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => {
                write_simple_error(stream, 502, "FFmpeg Spawn Failed", origin).await;
                return Ok(());
            }
        };
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill().await;
            write_simple_error(stream, 502, "FFmpeg Pipe Unavailable", origin).await;
            return Ok(());
        };

        let resp_hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nTransfer-Encoding: chunked\r\n{cors}{CSP_MEDIA_HDR}Cache-Control: no-store\r\nConnection: close\r\n\r\n"
        );
        if write_all_timeout(stream, resp_hdr.as_bytes()).await.is_err() {
            let _ = child.kill().await;
            let _ = child.wait().await;
            return Ok(());
        }

        let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
        let mut drain_buf = [0u8; 64];
        loop {
            let read_future = tokio::time::timeout(Duration::from_secs(45), stdout.read(&mut buf));
            tokio::select! {
                res = read_future => {
                    match res {
                        Ok(Ok(0)) => {
                            let _ = write_all_timeout(stream, b"0\r\n\r\n").await;
                            break;
                        }
                        Ok(Ok(n)) => {
                            let chunk_hdr = format!("{n:x}\r\n");
                            if write_all_timeout(stream, chunk_hdr.as_bytes()).await.is_err()
                                || write_all_timeout(stream, &buf[..n]).await.is_err()
                                || write_all_timeout(stream, b"\r\n").await.is_err()
                            {
                                let _ = child.kill().await;
                                break;
                            }
                        }
                        _ => {
                            let _ = child.kill().await;
                            break;
                        }
                    }
                }
                readable = stream.readable() => {
                    match readable {
                        Ok(()) => {
                            match stream.try_read(&mut drain_buf) {
                                Ok(0) => {
                                    // Client closed socket cleanly — kill FFmpeg immediately.
                                    let _ = child.kill().await;
                                    break;
                                }
                                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                                Err(_) => {
                                    let _ = child.kill().await;
                                    break;
                                }
                                Ok(_) => {}
                            }
                        }
                        Err(_) => {
                            let _ = child.kill().await;
                            break;
                        }
                    }
                }
            }
        }
        let _ = child.wait().await;
        Ok(())
    }

    async fn serve_remote(
        &self,
        stream: &mut TcpStream,
        ticket_id: &str,
        range_header: Option<&str>,
        is_head: bool,
        origin: Option<&str>,
    ) -> Result<(), String> {
        let target = self
            .registry
            .lock()
            .ok()
            .and_then(|r| r.tickets.get(ticket_id).cloned());
        let Some(StreamTicketTarget::RemoteHttp {
            url,
            extension,
            auth_header,
            ..
        }) = target
        else {
            write_simple_error(stream, 404, "Remote Ticket Not Found", origin).await;
            return Ok(());
        };

        let mut req = if is_head {
            self.http_client.head(url)
        } else {
            self.http_client.get(url)
        };
        if let Some((k, v)) = auth_header {
            req = req.header(k, v);
        }
        if let Some(rh) = range_header {
            if is_safe_client_range_header(rh) {
                req = req.header("Range", rh.trim());
            } else {
                write_simple_error(stream, 400, "Invalid Range Header", origin).await;
                return Ok(());
            }
        }

        let mut resp = match req.send().await {
            Ok(r) => r,
            Err(_) => {
                write_simple_error(stream, 502, "Remote Media Upstream Unreachable", origin).await;
                return Ok(());
            }
        };

        let status = resp.status();
        let code = status.as_u16();
        if code != 200 && code != 206 {
            let safe_code = if (400..=599).contains(&code) { code } else { 502 };
            write_simple_error(
                stream,
                safe_code,
                status.canonical_reason().unwrap_or("Upstream Error"),
                origin,
            )
            .await;
            return Ok(());
        }
        let mime = sanitize_media_mime(
            resp.headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            &extension,
        );
        let cors = cors_headers_for_origin(origin);

        let mut hdr = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\n{cors}{CSP_MEDIA_HDR}Connection: close\r\n",
            code,
            status.canonical_reason().unwrap_or("OK")
        );
        if let Some(cl_val) = resp
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
        {
            hdr.push_str(&format!("Content-Length: {cl_val}\r\n"));
        }
        if let Some(cr) = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .filter(|s| is_safe_http_content_range(s))
        {
            hdr.push_str(&format!("Content-Range: {}\r\n", cr.trim()));
        }
        hdr.push_str("\r\n");
        write_all_timeout(stream, hdr.as_bytes()).await?;
        if is_head {
            return Ok(());
        }

        while let Ok(Some(chunk)) = resp.chunk().await {
            if write_all_timeout(stream, &chunk).await.is_err() {
                break;
            }
        }
        Ok(())
    }

    async fn serve_frame(
        &self,
        stream: &mut TcpStream,
        ticket_id: &str,
        query: &HashMap<String, String>,
        origin: Option<&str>,
    ) -> Result<(), String> {
        let (target, ffmpeg_bin) = {
            let Ok(reg) = self.registry.lock() else {
                write_simple_error(stream, 500, "Registry Lock Error", origin).await;
                return Ok(());
            };
            (reg.tickets.get(ticket_id).cloned(), reg.ffmpeg_bin.clone())
        };
        let (Some(target), Some(ff)) = (target, ffmpeg_bin) else {
            write_simple_error(stream, 404, "Frame Preview Unavailable", origin).await;
            return Ok(());
        };
        let Ok(_permit) = self.ffmpeg_semaphore.clone().acquire_owned().await else {
            write_simple_error(stream, 503, "Frame Preview Busy", origin).await;
            return Ok(());
        };
        let ts_ms = query
            .get("ms")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let width = query
            .get("w")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(320);

        // Route remote streams through local authenticated `/remote/<ticket_id>` proxy so
        // credentials are never placed on FFmpeg's `argv`.
        let (src, hdrs) = match target {
            StreamTicketTarget::LocalFile { path, .. } => {
                (path.to_string_lossy().into_owned(), None)
            }
            StreamTicketTarget::RemoteHttp { url, auth_header, .. } => {
                if let Some(proxy_url) = self.internal_remote_proxy_url(ticket_id) {
                    (proxy_url, None)
                } else {
                    (url, auth_header.map(|(k, v)| format!("{k}: {v}\r\n")))
                }
            }
        };

        let sec = (ts_ms as f64) / 1000.0;
        let clamped_w = width.clamp(160, 1280);
        let lower_in = src.trim().to_ascii_lowercase();
        let proto_wl = if lower_in.starts_with("http://127.0.0.1:") {
            "http,tcp,pipe"
        } else if lower_in.starts_with("http://") || lower_in.starts_with("https://") {
            "http,https,tcp,tls,pipe"
        } else {
            "file,pipe"
        };
        let mut args: Vec<String> = vec![
            "-loglevel".into(),
            "error".into(),
            "-protocol_whitelist".into(),
            proto_wl.into(),
        ];
        if let Some(h) = hdrs
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty() && !v.contains('\0') && !v.trim_end_matches(['\r', '\n']).contains(['\r', '\n']))
        {
            args.push("-headers".into());
            args.push(h.into());
        }
        args.extend([
            "-ss".into(),
            format!("{sec:.3}"),
            "-i".into(),
            src,
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            format!("scale=min({clamped_w}\\,iw):-2"),
            "-q:v".into(),
            "4".into(),
            "-f".into(),
            "image2pipe".into(),
            "-vcodec".into(),
            "mjpeg".into(),
            "pipe:1".into(),
        ]);

        let jpeg = run_ffmpeg_pipe_bytes(&ff, &args, Duration::from_secs(12), MAX_ART_BYTES).await;

        let cors = cors_headers_for_origin(origin);
        match jpeg {
            Ok(bytes) if bytes.len() >= 128 => {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=120\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = write_all_timeout(stream, hdr.as_bytes()).await;
                let _ = write_all_timeout(stream, &bytes).await;
            }
            _ => {
                write_simple_error(stream, 404, "Frame Extraction Failed", origin).await;
            }
        }
        Ok(())
    }

    async fn serve_font(
        &self,
        stream: &mut TcpStream,
        font_id: &str,
        is_head: bool,
        origin: Option<&str>,
        if_none_match: Option<&str>,
    ) -> Result<(), String> {
        let path = self
            .registry
            .lock()
            .ok()
            .and_then(|r| r.fonts.get(font_id).cloned());
        let Some(path) = path else {
            write_simple_error(stream, 404, "Font Not Found", origin).await;
            return Ok(());
        };
        let mut file = match tokio::fs::File::open(&path).await {
            Ok(f) => f,
            Err(_) => {
                write_simple_error(stream, 404, "Font Unreadable", origin).await;
                return Ok(());
            }
        };
        let meta = match file.metadata().await {
            Ok(m) if m.is_file() && m.len() <= MAX_FONT_BYTES => m,
            _ => {
                write_simple_error(stream, 413, "Font Unreadable Or Too Large", origin).await;
                return Ok(());
            }
        };
        let total = meta.len();
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let etag = format!("\"{total}-{mtime_ns}\"");
        let cors = cors_headers_for_origin(origin);
        if if_none_match.is_some_and(|v| v.trim() == etag) {
            let hdr = format!(
                "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n"
            );
            let _ = write_all_timeout(stream, hdr.as_bytes()).await;
            return Ok(());
        }
        let ext = lowercase_extension(&path.to_string_lossy());
        let mime = mime_type_for_media_extension(&ext);
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {total}\r\nETag: {etag}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n"
        );
        if write_all_timeout(stream, hdr.as_bytes()).await.is_err() || is_head || total == 0 {
            return Ok(());
        }
        let mut remaining = total;
        let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
        while remaining > 0 {
            let to_read = (remaining as usize).min(buf.len());
            let Ok(n) = file.read(&mut buf[..to_read]).await else {
                break;
            };
            if n == 0 {
                break;
            }
            if write_all_timeout(stream, &buf[..n]).await.is_err() {
                break;
            }
            remaining -= n as u64;
        }
        Ok(())
    }

    async fn serve_art(
        &self,
        stream: &mut TcpStream,
        art_id: &str,
        is_head: bool,
        origin: Option<&str>,
        if_none_match: Option<&str>,
    ) -> Result<(), String> {
        let (target, ffmpeg_bin) = {
            let Ok(reg) = self.registry.lock() else {
                write_simple_error(stream, 500, "Registry Lock Error", origin).await;
                return Ok(());
            };
            (reg.arts.get(art_id).cloned(), reg.ffmpeg_bin.clone())
        };
        let Some(target) = target else {
            write_simple_error(stream, 404, "Artwork Not Found", origin).await;
            return Ok(());
        };
        let cors = cors_headers_for_origin(origin);

        // Stream local artwork directly from disk in 64 KB chunks with ETag / 304 support
        // (avoids allocating 16 MB buffers in RAM on every WebView paint/refresh).
        if let ArtAssetTarget::LocalImage(p) = target {
            let mut file = match tokio::fs::File::open(&p).await {
                Ok(f) => f,
                Err(_) => {
                    write_simple_error(stream, 404, "Image Unreadable", origin).await;
                    return Ok(());
                }
            };
            let meta = match file.metadata().await {
                Ok(m) if m.is_file() && m.len() <= MAX_ART_BYTES as u64 => m,
                _ => {
                    write_simple_error(stream, 413, "Image Too Large", origin).await;
                    return Ok(());
                }
            };
            let total = meta.len();
            let mtime_ns = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let etag = format!("\"{total}-{mtime_ns}\"");
            if if_none_match.is_some_and(|v| v.trim() == etag) {
                let hdr = format!(
                    "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n"
                );
                let _ = write_all_timeout(stream, hdr.as_bytes()).await;
                return Ok(());
            }
            let ext = lowercase_extension(&p.to_string_lossy());
            let mime = sanitize_media_mime(None, &ext);
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {total}\r\nETag: {etag}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n"
            );
            if write_all_timeout(stream, hdr.as_bytes()).await.is_err() || is_head || total == 0 {
                return Ok(());
            }
            let mut remaining = total;
            let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
            while remaining > 0 {
                let to_read = (remaining as usize).min(buf.len());
                let Ok(n) = file.read(&mut buf[..to_read]).await else {
                    break;
                };
                if n == 0 {
                    break;
                }
                if write_all_timeout(stream, &buf[..n]).await.is_err() {
                    break;
                }
                remaining -= n as u64;
            }
            return Ok(());
        }

        let (bytes, mime): (Vec<u8>, String) = match target {
            ArtAssetTarget::LocalImage(_) => unreachable!(),
            ArtAssetTarget::EmbeddedAudioCover(p) => {
                // Serve from bounded LRU cache first (lock dropped cleanly before any `.await`)
                let cached_cover = self
                    .registry
                    .lock()
                    .ok()
                    .and_then(|reg| reg.cover_cache.get(art_id).cloned());
                if let Some(data) = cached_cover {
                    let etag = format!("\"{art_id}-{}\"", data.len());
                    if if_none_match.is_some_and(|v| v.trim() == etag) {
                        let hdr = format!(
                            "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n"
                        );
                        let _ = write_all_timeout(stream, hdr.as_bytes()).await;
                        return Ok(());
                    }
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nETag: {etag}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = write_all_timeout(stream, hdr.as_bytes()).await;
                    if !is_head {
                        let _ = write_all_timeout(stream, &data).await;
                    }
                    return Ok(());
                }
                let Some(ff) = ffmpeg_bin else {
                    write_simple_error(stream, 404, "FFmpeg Required For Cover", origin).await;
                    return Ok(());
                };
                let Ok(_permit) = self.ffmpeg_semaphore.clone().acquire_owned().await else {
                    write_simple_error(stream, 503, "Cover Extractor Busy", origin).await;
                    return Ok(());
                };
                let args: Vec<String> = vec![
                    "-loglevel".into(),
                    "error".into(),
                    "-protocol_whitelist".into(),
                    "file,pipe".into(),
                    "-i".into(),
                    p.to_string_lossy().into_owned(),
                    "-an".into(),
                    "-vcodec".into(),
                    "mjpeg".into(),
                    "-frames:v".into(),
                    "1".into(),
                    "-f".into(),
                    "image2pipe".into(),
                    "pipe:1".into(),
                ];
                let res =
                    run_ffmpeg_pipe_bytes(&ff, &args, Duration::from_secs(10), MAX_ART_BYTES).await;
                match res {
                    Ok(b) if b.len() >= 128 && b.len() <= MAX_ART_BYTES => {
                        if let Ok(mut reg) = self.registry.lock() {
                            reg.insert_cover_cache(art_id.to_string(), b.clone());
                        }
                        (b, "image/jpeg".to_string())
                    }
                    _ => {
                        write_simple_error(stream, 404, "No Embedded Cover", origin).await;
                        return Ok(());
                    }
                }
            }
            ArtAssetTarget::RemoteImage { url, auth_header } => {
                let mut req = self.http_client.get(url);
                if let Some((k, v)) = auth_header {
                    req = req.header(k, v);
                }
                match req.send().await {
                    Ok(mut r) if r.status().is_success() => {
                        if r.content_length().is_some_and(|cl| cl > MAX_ART_BYTES as u64) {
                            write_simple_error(stream, 413, "Remote Image Too Large", origin)
                                .await;
                            return Ok(());
                        }
                        let ct = sanitize_media_mime(
                            r.headers()
                                .get(reqwest::header::CONTENT_TYPE)
                                .and_then(|v| v.to_str().ok()),
                            "jpg",
                        );
                        let mut buf = Vec::new();
                        while let Ok(Some(chunk)) = r.chunk().await {
                            if buf.len().saturating_add(chunk.len()) > MAX_ART_BYTES {
                                write_simple_error(stream, 413, "Remote Image Too Large", origin)
                                    .await;
                                return Ok(());
                            }
                            buf.extend_from_slice(&chunk);
                        }
                        (buf, ct)
                    }
                    _ => {
                        write_simple_error(stream, 404, "Remote Image Unavailable", origin).await;
                        return Ok(());
                    }
                }
            }
        };

        let etag = format!("\"{art_id}-{}\"", bytes.len());
        if if_none_match.is_some_and(|v| v.trim() == etag) {
            let hdr = format!(
                "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n"
            );
            let _ = write_all_timeout(stream, hdr.as_bytes()).await;
            return Ok(());
        }
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nETag: {etag}\r\n{cors}{CSP_SANDBOX_HDR}Cache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        let _ = write_all_timeout(stream, hdr.as_bytes()).await;
        if !is_head {
            let _ = write_all_timeout(stream, &bytes).await;
        }
        Ok(())
    }
}

/// Runs an FFmpeg pipe command asynchronously with `kill_on_drop(true)` and a strict timeout +
/// byte cap so timed-out or canceled requests genuinely terminate the FFmpeg child process.
async fn run_ffmpeg_pipe_bytes(
    ffmpeg_bin: &std::path::Path,
    args: &[String],
    timeout: Duration,
    max_bytes: usize,
) -> Result<Vec<u8>, ()> {
    let mut cmd = TokioCommand::new(ffmpeg_bin);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let mut child = cmd.spawn().map_err(|_| ())?;
    let mut stdout = child.stdout.take().ok_or(())?;

    let read_res = tokio::time::timeout(timeout, async {
        let mut out = Vec::new();
        let mut buf = [0u8; 16 * 1024];
        loop {
            let n = stdout.read(&mut buf).await.map_err(|_| ())?;
            if n == 0 {
                break;
            }
            if out.len().saturating_add(n) > max_bytes {
                return Err(());
            }
            out.extend_from_slice(&buf[..n]);
        }
        let status = child.wait().await.map_err(|_| ())?;
        if !status.success() {
            return Err(());
        }
        Ok(out)
    })
    .await;

    match read_res {
        Ok(Ok(bytes)) => Ok(bytes),
        _ => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(())
        }
    }
}

fn parse_query_params(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if !k.is_empty() {
                map.insert(k.to_string(), v.to_string());
            }
        }
    }
    map
}

async fn write_simple_error(stream: &mut TcpStream, code: u16, msg: &str, origin: Option<&str>) {
    let body = msg.as_bytes();
    let cors = cors_headers_for_origin(origin);
    let resp = format!(
        "HTTP/1.1 {code} {msg}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n{cors}{CSP_SANDBOX_HDR}Connection: close\r\n\r\n",
        body.len()
    );
    let _ = write_all_timeout(stream, resp.as_bytes()).await;
    let _ = write_all_timeout(stream, body).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_and_range_guards_reject_malformed_headers() {
        assert!(constant_time_eq_bytes(b"token123", b"token123"));
        assert!(!constant_time_eq_bytes(b"token123", b"token124"));
        assert!(!constant_time_eq_bytes(b"token123", b"token12"));

        assert!(is_safe_http_content_range("bytes 0-1023/2048"));
        assert!(is_safe_http_content_range("bytes */2048"));
        assert!(!is_safe_http_content_range("bytes 0-10\r\nX-Injected: 1"));
        assert!(!is_safe_http_content_range("items 0-10/20"));

        assert!(is_safe_client_range_header("bytes=0-1023"));
        assert!(is_safe_client_range_header("bytes=1024-"));
        assert!(is_safe_client_range_header("bytes=-512"));
        assert!(!is_safe_client_range_header("bytes=0-10\r\nHost: evil"));
        assert!(!is_safe_client_range_header("bytes=-"));

        // Never emit wildcard CORS when Origin is absent or untrusted
        assert!(!cors_headers_for_origin(None).contains("Access-Control-Allow-Origin"));
        assert!(cors_headers_for_origin(None).contains("X-Content-Type-Options: nosniff"));
        assert!(
            !cors_headers_for_origin(Some("https://evil.example"))
                .contains("Access-Control-Allow-Origin")
        );
        assert!(cors_headers_for_origin(Some("http://tauri.localhost"))
            .contains("Access-Control-Allow-Origin: http://tauri.localhost"));

        // Deterministic art IDs deduplicate repeated registrations to preserve HTTP cache
        let srv = MediaStreamServer::new();
        let id1 = srv.register_art(ArtAssetTarget::RemoteImage {
            url: "https://example.com/poster.jpg".to_string(),
            auth_header: None,
        });
        let id2 = srv.register_art(ArtAssetTarget::RemoteImage {
            url: "https://example.com/poster.jpg".to_string(),
            auth_header: None,
        });
        assert_eq!(id1, id2);
        assert!(CSP_SANDBOX_HDR.contains("sandbox"));
        assert!(CSP_MEDIA_HDR.contains("media-src 'self'"));
    }
}
