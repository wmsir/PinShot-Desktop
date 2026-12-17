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
use pinshot_media::{
    build_live_stream_ffmpeg_args, extract_embedded_cover_jpeg_ffmpeg, extract_frame_jpeg_ffmpeg,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command as TokioCommand;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024;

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
    fonts: HashMap<String, PathBuf>,
    arts: HashMap<String, ArtAssetTarget>,
    ffmpeg_bin: Option<PathBuf>,
}

impl MediaStreamRegistry {
    fn new() -> Self {
        Self {
            tickets: HashMap::new(),
            fonts: HashMap::new(),
            arts: HashMap::new(),
            ffmpeg_bin: None,
        }
    }
}

pub struct MediaStreamServer {
    token: String,
    port: OnceLock<u16>,
    registry: Arc<Mutex<MediaStreamRegistry>>,
    http_client: reqwest::Client,
}

impl MediaStreamServer {
    pub fn new() -> Arc<Self> {
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Arc::new(Self {
            token,
            port: OnceLock::new(),
            registry: Arc::new(Mutex::new(MediaStreamRegistry::new())),
            http_client,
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
            // Another concurrent caller already started a listener; drop ours and return theirs.
            return Ok(*self.port.get().unwrap_or(&local_port));
        }

        let server = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((socket, _addr)) => {
                        let srv = Arc::clone(&server);
                        tauri::async_runtime::spawn(async move {
                            let _ = srv.handle_connection(socket).await;
                        });
                    }
                    Err(_) => {
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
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

    pub fn register_ticket(&self, target: StreamTicketTarget) -> String {
        let id = format!("mt_{}", uuid::Uuid::new_v4().simple());
        if let Ok(mut reg) = self.registry.lock() {
            if reg.tickets.len() > 256 {
                reg.tickets.clear();
            }
            reg.tickets.insert(id.clone(), target);
        }
        id
    }

    pub fn register_font(&self, path: PathBuf) -> String {
        let id = format!("fnt_{}", uuid::Uuid::new_v4().simple());
        if let Ok(mut reg) = self.registry.lock() {
            if reg.fonts.len() > 128 {
                reg.fonts.clear();
            }
            reg.fonts.insert(id.clone(), path);
        }
        id
    }

    pub fn register_art(&self, target: ArtAssetTarget) -> String {
        let id = format!("art_{}", uuid::Uuid::new_v4().simple());
        if let Ok(mut reg) = self.registry.lock() {
            if reg.arts.len() > 512 {
                reg.arts.clear();
            }
            reg.arts.insert(id.clone(), target);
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
        loop {
            let n = stream.read(&mut tmp).await.map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok(());
            }
            req_buf.extend_from_slice(&tmp[..n]);
            if req_buf.windows(4).any(|w| w == b"\r\n\r\n") || req_buf.len() >= MAX_HEADER_BYTES {
                break;
            }
        }

        let header_str = String::from_utf8_lossy(&req_buf);
        let mut lines = header_str.lines();
        let request_line = lines.next().unwrap_or("");
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("GET");
        let full_target = parts.next().unwrap_or("/");

        if method == "OPTIONS" {
            let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range, Content-Type\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes()).await;
            return Ok(());
        }
        if method != "GET" && method != "HEAD" {
            write_simple_error(&mut stream, 405, "Method Not Allowed").await;
            return Ok(());
        }
        let is_head = method == "HEAD";

        let mut range_header: Option<String> = None;
        for line in lines {
            if line.is_empty() {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("range") {
                    range_header = Some(v.trim().to_string());
                }
            }
        }

        let (path_only, query_str) = full_target.split_once('?').unwrap_or((full_target, ""));
        let prefix = format!("/s/{}/", self.token);
        let Some(rest) = path_only.strip_prefix(&prefix) else {
            write_simple_error(&mut stream, 403, "Forbidden").await;
            return Ok(());
        };
        let Some((route, id)) = rest.split_once('/') else {
            write_simple_error(&mut stream, 404, "Not Found").await;
            return Ok(());
        };

        let query = parse_query_params(query_str);
        match route {
            "direct" => self.serve_direct(&mut stream, id, range_header.as_deref(), is_head).await,
            "transcode" => self.serve_transcode(&mut stream, id, &query, is_head).await,
            "remote" => self.serve_remote(&mut stream, id, range_header.as_deref(), is_head).await,
            "frame" => self.serve_frame(&mut stream, id, &query).await,
            "font" => self.serve_font(&mut stream, id, is_head).await,
            "art" => self.serve_art(&mut stream, id, is_head).await,
            _ => {
                write_simple_error(&mut stream, 404, "Unknown Route").await;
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
    ) -> Result<(), String> {
        let target = self
            .registry
            .lock()
            .ok()
            .and_then(|r| r.tickets.get(ticket_id).cloned());
        let Some(StreamTicketTarget::LocalFile { path, extension, .. }) = target else {
            write_simple_error(stream, 404, "Media Ticket Not Found").await;
            return Ok(());
        };

        let meta = match tokio::fs::metadata(&path).await {
            Ok(m) if m.is_file() => m,
            _ => {
                write_simple_error(stream, 404, "Media File Missing").await;
                return Ok(());
            }
        };
        let total = meta.len();
        let mime = mime_type_for_media_extension(&extension);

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
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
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
            "{status_line}\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {content_len}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n"
        );
        if let Some(cr) = content_range_hdr {
            headers.push_str(&cr);
        }
        headers.push_str("\r\n");
        stream.write_all(headers.as_bytes()).await.map_err(|e| e.to_string())?;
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
            if stream.write_all(&buf[..n]).await.is_err() {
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
    ) -> Result<(), String> {
        let (target, ffmpeg_bin) = {
            let Ok(reg) = self.registry.lock() else {
                write_simple_error(stream, 500, "Registry Lock Error").await;
                return Ok(());
            };
            (reg.tickets.get(ticket_id).cloned(), reg.ffmpeg_bin.clone())
        };
        let Some(target) = target else {
            write_simple_error(stream, 404, "Ticket Not Found").await;
            return Ok(());
        };
        let Some(ff) = ffmpeg_bin else {
            write_simple_error(stream, 503, "FFmpeg Plugin Not Installed").await;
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
                let hdr = auth_header.map(|(k, v)| format!("{k}: {v}\r\n"));
                (url, is_audio_only, strategy, hdr)
            }
        };

        let mime = if is_audio_only {
            "audio/flac"
        } else {
            "video/mp4"
        };
        let resp_hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nTransfer-Encoding: chunked\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(resp_hdr.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        if is_head {
            let _ = stream.write_all(b"0\r\n\r\n").await;
            return Ok(());
        }

        let args = build_live_stream_ffmpeg_args(
            &source_input,
            strategy,
            is_audio_only,
            start_sec,
            audio_idx,
            extra_headers.as_deref(),
        );

        let mut cmd = TokioCommand::new(&ff);
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => return Ok(()),
        };
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill().await;
            return Ok(());
        };

        let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
        loop {
            match stdout.read(&mut buf).await {
                Ok(0) => {
                    let _ = stream.write_all(b"0\r\n\r\n").await;
                    break;
                }
                Ok(n) => {
                    let chunk_hdr = format!("{n:x}\r\n");
                    if stream.write_all(chunk_hdr.as_bytes()).await.is_err()
                        || stream.write_all(&buf[..n]).await.is_err()
                        || stream.write_all(b"\r\n").await.is_err()
                    {
                        let _ = child.kill().await;
                        break;
                    }
                }
                Err(_) => {
                    let _ = child.kill().await;
                    break;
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
            write_simple_error(stream, 404, "Remote Ticket Not Found").await;
            return Ok(());
        };

        let mut req = if is_head {
            self.http_client.head(&url)
        } else {
            self.http_client.get(&url)
        };
        if let Some((k, v)) = auth_header {
            req = req.header(k, v);
        }
        if let Some(rh) = range_header {
            req = req.header("Range", rh);
        }

        let mut resp = match req.send().await {
            Ok(r) => r,
            Err(_) => {
                write_simple_error(stream, 502, "Remote Media Upstream Unreachable").await;
                return Ok(());
            }
        };

        let status = resp.status();
        let mime = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .unwrap_or_else(|| mime_type_for_media_extension(&extension).to_string());

        let mut hdr = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n",
            status.as_u16(),
            status.canonical_reason().unwrap_or("OK")
        );
        if let Some(cl) = resp
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
        {
            hdr.push_str(&format!("Content-Length: {cl}\r\n"));
        }
        if let Some(cr) = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
        {
            hdr.push_str(&format!("Content-Range: {cr}\r\n"));
        }
        hdr.push_str("\r\n");
        stream.write_all(hdr.as_bytes()).await.map_err(|e| e.to_string())?;
        if is_head {
            return Ok(());
        }

        while let Ok(Some(chunk)) = resp.chunk().await {
            if stream.write_all(&chunk).await.is_err() {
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
    ) -> Result<(), String> {
        let (target, ffmpeg_bin) = {
            let Ok(reg) = self.registry.lock() else {
                write_simple_error(stream, 500, "Registry Lock Error").await;
                return Ok(());
            };
            (reg.tickets.get(ticket_id).cloned(), reg.ffmpeg_bin.clone())
        };
        let (Some(target), Some(ff)) = (target, ffmpeg_bin) else {
            write_simple_error(stream, 404, "Frame Preview Unavailable").await;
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

        let (src, hdrs) = match target {
            StreamTicketTarget::LocalFile { path, .. } => (path.to_string_lossy().into_owned(), None),
            StreamTicketTarget::RemoteHttp { url, auth_header, .. } => {
                (url, auth_header.map(|(k, v)| format!("{k}: {v}\r\n")))
            }
        };

        let jpeg = tokio::task::spawn_blocking(move || {
            extract_frame_jpeg_ffmpeg(&ff, &src, ts_ms, width, hdrs.as_deref())
        })
        .await
        .map_err(|e| e.to_string())?;

        match jpeg {
            Ok(bytes) => {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: public, max-age=120\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(hdr.as_bytes()).await;
                let _ = stream.write_all(&bytes).await;
            }
            Err(_) => {
                write_simple_error(stream, 404, "Frame Extraction Failed").await;
            }
        }
        Ok(())
    }

    async fn serve_font(
        &self,
        stream: &mut TcpStream,
        font_id: &str,
        is_head: bool,
    ) -> Result<(), String> {
        let path = self
            .registry
            .lock()
            .ok()
            .and_then(|r| r.fonts.get(font_id).cloned());
        let Some(path) = path else {
            write_simple_error(stream, 404, "Font Not Found").await;
            return Ok(());
        };
        let bytes = match tokio::fs::read(&path).await {
            Ok(b) => b,
            Err(_) => {
                write_simple_error(stream, 404, "Font Unreadable").await;
                return Ok(());
            }
        };
        let ext = lowercase_extension(&path.to_string_lossy());
        let mime = mime_type_for_media_extension(&ext);
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        let _ = stream.write_all(hdr.as_bytes()).await;
        if !is_head {
            let _ = stream.write_all(&bytes).await;
        }
        Ok(())
    }

    async fn serve_art(
        &self,
        stream: &mut TcpStream,
        art_id: &str,
        is_head: bool,
    ) -> Result<(), String> {
        let (target, ffmpeg_bin) = {
            let Ok(reg) = self.registry.lock() else {
                write_simple_error(stream, 500, "Registry Lock Error").await;
                return Ok(());
            };
            (reg.arts.get(art_id).cloned(), reg.ffmpeg_bin.clone())
        };
        let Some(target) = target else {
            write_simple_error(stream, 404, "Artwork Not Found").await;
            return Ok(());
        };

        let (bytes, mime): (Vec<u8>, &'static str) = match target {
            ArtAssetTarget::LocalImage(p) => {
                let Ok(b) = tokio::fs::read(&p).await else {
                    write_simple_error(stream, 404, "Image Unreadable").await;
                    return Ok(());
                };
                let ext = lowercase_extension(&p.to_string_lossy());
                (b, mime_type_for_media_extension(&ext))
            }
            ArtAssetTarget::EmbeddedAudioCover(p) => {
                let Some(ff) = ffmpeg_bin else {
                    write_simple_error(stream, 404, "FFmpeg Required For Cover").await;
                    return Ok(());
                };
                let res = tokio::task::spawn_blocking(move || {
                    extract_embedded_cover_jpeg_ffmpeg(&ff, &p)
                })
                .await
                .map_err(|e| e.to_string())?;
                match res {
                    Ok(b) => (b, "image/jpeg"),
                    Err(_) => {
                        write_simple_error(stream, 404, "No Embedded Cover").await;
                        return Ok(());
                    }
                }
            }
            ArtAssetTarget::RemoteImage { url, auth_header } => {
                let mut req = self.http_client.get(&url);
                if let Some((k, v)) = auth_header {
                    req = req.header(k, v);
                }
                match req.send().await {
                    Ok(r) if r.status().is_success() => {
                        let b = r.bytes().await.unwrap_or_default().to_vec();
                        (b, "image/jpeg")
                    }
                    _ => {
                        write_simple_error(stream, 404, "Remote Image Unavailable").await;
                        return Ok(());
                    }
                }
            }
        };

        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        let _ = stream.write_all(hdr.as_bytes()).await;
        if !is_head {
            let _ = stream.write_all(&bytes).await;
        }
        Ok(())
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

async fn write_simple_error(stream: &mut TcpStream, code: u16, msg: &str) {
    let body = msg.as_bytes();
    let resp = format!(
        "HTTP/1.1 {code} {msg}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.write_all(body).await;
}
