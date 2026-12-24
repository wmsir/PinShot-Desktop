use crate::native_engine::{MediaError, MediaResult};
use pinshot_core::types::{
    FfmpegDetectedCandidate, FfmpegDownloadGuide, FfmpegPluginStatus, VideoTranscodeProfile,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const FFMPEG_MIN_MAJOR_VERSION: u32 = 5;
pub const FFMPEG_MIN_VERSION_LABEL: &str = "5.0";
pub const FFMPEG_RECOMMENDED_VERSION_LABEL: &str = "7.0+";
pub const FFMPEG_OFFICIAL_SITE_URL: &str = "https://ffmpeg.org/download.html";
const MAX_FFMPEG_EXTRACTED_BINARY_BYTES: u64 = 260 * 1024 * 1024;
const MAX_FFMPEG_ARCHIVE_BYTES: u64 = 220 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficialFfmpegDownloadPlan {
    pub guide: FfmpegDownloadGuide,
    pub primary_zip_url: String,
    pub primary_sha256_url: Option<String>,
    pub ffprobe_zip_url: Option<String>,
    pub max_archive_bytes: u64,
}

/// Returns the official FFmpeg download metadata & verified static-build archive URL(s)
/// for the current operating system and CPU architecture.
pub fn current_official_ffmpeg_download_plan() -> OfficialFfmpegDownloadPlan {
    #[cfg(target_os = "windows")]
    {
        OfficialFfmpegDownloadPlan {
            guide: FfmpegDownloadGuide {
                official_site_url: FFMPEG_OFFICIAL_SITE_URL.to_string(),
                platform_builds_url: "https://www.gyan.dev/ffmpeg/builds/".to_string(),
                platform_label: "Windows 64 位（ffmpeg.org 官方推荐发布包 · 含 ffmpeg 与 ffprobe）"
                    .to_string(),
                min_version: FFMPEG_MIN_VERSION_LABEL.to_string(),
                recommended_version: FFMPEG_RECOMMENDED_VERSION_LABEL.to_string(),
                auto_download_supported: true,
                estimated_size_label: "约 100–120 MB".to_string(),
                manual_hint: "访问官网或 Windows 推荐发布页下载 ffmpeg-release-essentials.zip 并解压，再点击「指定 ffmpeg 路径」选择 bin/ffmpeg.exe（同目录 ffprobe.exe 自动联动）。".to_string(),
            },
            primary_zip_url: "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"
                .to_string(),
            primary_sha256_url: Some(
                "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256"
                    .to_string(),
            ),
            ffprobe_zip_url: None,
            max_archive_bytes: MAX_FFMPEG_ARCHIVE_BYTES,
        }
    }
    #[cfg(target_os = "macos")]
    {
        let arch_slug = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "amd64"
        };
        let arch_label = if cfg!(target_arch = "aarch64") {
            "macOS Apple Silicon (arm64)"
        } else {
            "macOS Intel (x64)"
        };
        OfficialFfmpegDownloadPlan {
            guide: FfmpegDownloadGuide {
                official_site_url: FFMPEG_OFFICIAL_SITE_URL.to_string(),
                platform_builds_url: "https://ffmpeg.martin-riedl.de/".to_string(),
                platform_label: format!("{arch_label}（官方正式版静态包 · 含 ffmpeg 与 ffprobe）"),
                min_version: FFMPEG_MIN_VERSION_LABEL.to_string(),
                recommended_version: FFMPEG_RECOMMENDED_VERSION_LABEL.to_string(),
                auto_download_supported: true,
                estimated_size_label: "约 55–65 MB".to_string(),
                manual_hint: "可一键下载安装，或在终端运行 brew install ffmpeg 后点击「自动检测本机 FFmpeg」。".to_string(),
            },
            primary_zip_url: format!(
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/{arch_slug}/release/ffmpeg.zip"
            ),
            primary_sha256_url: None,
            ffprobe_zip_url: Some(format!(
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/{arch_slug}/release/ffprobe.zip"
            )),
            max_archive_bytes: MAX_FFMPEG_ARCHIVE_BYTES,
        }
    }
    #[cfg(target_os = "linux")]
    {
        let arch_slug = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "amd64"
        };
        OfficialFfmpegDownloadPlan {
            guide: FfmpegDownloadGuide {
                official_site_url: FFMPEG_OFFICIAL_SITE_URL.to_string(),
                platform_builds_url: "https://ffmpeg.martin-riedl.de/".to_string(),
                platform_label: format!("Linux ({arch_slug} · 官方正式版静态包 · 含 ffmpeg 与 ffprobe)"),
                min_version: FFMPEG_MIN_VERSION_LABEL.to_string(),
                recommended_version: FFMPEG_RECOMMENDED_VERSION_LABEL.to_string(),
                auto_download_supported: true,
                estimated_size_label: "约 55–65 MB".to_string(),
                manual_hint: "可一键下载安装，或通过系统包管理器安装（如 sudo apt install ffmpeg）后点击「自动检测本机 FFmpeg」。".to_string(),
            },
            primary_zip_url: format!(
                "https://ffmpeg.martin-riedl.de/redirect/latest/linux/{arch_slug}/release/ffmpeg.zip"
            ),
            primary_sha256_url: None,
            ffprobe_zip_url: Some(format!(
                "https://ffmpeg.martin-riedl.de/redirect/latest/linux/{arch_slug}/release/ffprobe.zip"
            )),
            max_archive_bytes: MAX_FFMPEG_ARCHIVE_BYTES,
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        OfficialFfmpegDownloadPlan {
            guide: FfmpegDownloadGuide {
                official_site_url: FFMPEG_OFFICIAL_SITE_URL.to_string(),
                platform_builds_url: FFMPEG_OFFICIAL_SITE_URL.to_string(),
                platform_label: std::env::consts::OS.to_string(),
                min_version: FFMPEG_MIN_VERSION_LABEL.to_string(),
                recommended_version: FFMPEG_RECOMMENDED_VERSION_LABEL.to_string(),
                auto_download_supported: false,
                estimated_size_label: String::new(),
                manual_hint: "请前往 ffmpeg.org 官网下载对应平台的 FFmpeg 5.0 及以上正式版后手动指定路径。".to_string(),
            },
            primary_zip_url: String::new(),
            primary_sha256_url: None,
            ffprobe_zip_url: None,
            max_archive_bytes: MAX_FFMPEG_ARCHIVE_BYTES,
        }
    }
}

/// Parses a 64-character hex SHA-256 digest from checksum files (e.g. `<hex>` or `<hex>  file.zip`).
pub fn parse_sha256_text(raw: &str) -> Option<String> {
    for token in raw.split_whitespace() {
        let cleaned = token.trim().to_ascii_lowercase();
        if cleaned.len() == 64 && cleaned.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(cleaned);
        }
    }
    None
}

/// Parses `(major, minor)` from an `ffmpeg -version` banner line (e.g. `ffmpeg version 7.1`,
/// `ffmpeg version n6.1.1-3ubuntu5`, `ffmpeg version 9.1-essentials_build-www.gyan.dev`).
pub fn parse_ffmpeg_semver(version_line: &str) -> Option<(u32, u32)> {
    let trimmed = version_line.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower.strip_prefix("ffmpeg version")?.trim_start();
    let token = rest.split_whitespace().next()?;
    let stripped = token.strip_prefix('n').or_else(|| token.strip_prefix('v')).unwrap_or(token);
    // Ignore git master snapshots like `N-117234-g...` or date snapshots `2025-10-01-...`
    if stripped.contains('-') {
        let before_dash = stripped.split('-').next().unwrap_or("");
        if !before_dash.contains('.') {
            return None;
        }
    }
    let mut parts = stripped.split('.');
    let major_str: String = parts.next()?.chars().take_while(|c| c.is_ascii_digit()).collect();
    let minor_str: String = parts.next()?.chars().take_while(|c| c.is_ascii_digit()).collect();
    if major_str.is_empty() || minor_str.is_empty() {
        return None;
    }
    let major = major_str.parse::<u32>().ok()?;
    let minor = minor_str.parse::<u32>().ok()?;
    // Guard against date-like 4-digit years mistakenly parsed as major
    if major >= 2000 {
        return None;
    }
    Some((major, minor))
}

/// Returns `true` when the FFmpeg version meets or exceeds `FFMPEG_MIN_MAJOR_VERSION` (5.0),
/// or is a modern git/date snapshot build where no older semver is indicated.
pub fn is_ffmpeg_version_sufficient(version_line: &str) -> bool {
    match parse_ffmpeg_semver(version_line) {
        Some((major, _minor)) => major >= FFMPEG_MIN_MAJOR_VERSION,
        None => true,
    }
}

#[derive(Debug, Clone)]
struct CachedSha256Entry {
    file_len: u64,
    modified_ns: u128,
    sha256: String,
}

static SHA256_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedSha256Entry>>> = OnceLock::new();

fn sha256_cache() -> &'static Mutex<HashMap<PathBuf, CachedSha256Entry>> {
    SHA256_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn compute_file_sha256_cached(path: &Path) -> MediaResult<String> {
    const CACHE_MIN_BYTES: u64 = 1024 * 1024;
    let meta = fs::metadata(path)
        .map_err(|e| MediaError::Plugin(format!("stat '{}' failed: {e}", path.display())))?;
    let file_len = meta.len();
    let modified_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    if file_len >= CACHE_MIN_BYTES && modified_ns > 0 {
        if let Ok(guard) = sha256_cache().lock() {
            if let Some(hit) = guard.get(path) {
                if hit.file_len == file_len && hit.modified_ns == modified_ns {
                    return Ok(hit.sha256.clone());
                }
            }
        }
    }

    let digest = compute_file_sha256(path)?;
    if file_len >= CACHE_MIN_BYTES && modified_ns > 0 {
        if let Ok(mut guard) = sha256_cache().lock() {
            guard.insert(
                path.to_path_buf(),
                CachedSha256Entry {
                    file_len,
                    modified_ns,
                    sha256: digest.clone(),
                },
            );
        }
    }
    Ok(digest)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FfmpegPluginManifest {
    sha256: String,
    version: String,
    verified: bool,
    #[serde(default = "default_plugin_source_kind")]
    source_kind: String, // "plugin" | "system"
    #[serde(default)]
    system_path: String,
}

fn default_plugin_source_kind() -> String {
    "plugin".to_string()
}

fn safe_ffmpeg_local_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if raw.starts_with('-') {
        format!("./{raw}")
    } else {
        raw.into_owned()
    }
}

pub(crate) fn is_unc_network_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let lower = s.to_ascii_lowercase();
    s.starts_with("\\\\")
        || s.starts_with("//")
        || lower.starts_with("\\\\?\\unc\\")
        || lower.starts_with("//?/unc/")
}

fn ffmpeg_capabilities() -> Vec<String> {
    vec![
        "webm_vp9".to_string(),
        "mov_export".to_string(),
        "mp3_audio_extract".to_string(),
        "video_trim_speed".to_string(),
        "hq_palettegen_gif".to_string(),
    ]
}

/// Extracts a clean first-line `ffmpeg version ...` signature from stdout, rejecting unrelated binaries.
pub fn parse_ffmpeg_version_output(stdout: &str) -> Option<String> {
    let first = stdout.lines().next()?.trim();
    if first.to_ascii_lowercase().starts_with("ffmpeg version") {
        Some(first.to_string())
    } else {
        None
    }
}

/// Builds a valid FFmpeg `atempo` filter chain covering `0.25x..=8.0x` (each filter stage is `0.5..=2.0`).
pub fn build_atempo_filter_chain(speed_factor: f64) -> String {
    let mut rem = speed_factor.clamp(0.25, 8.0);
    let mut stages = Vec::new();
    while rem > 2.0 + 1e-4 {
        stages.push("atempo=2.0".to_string());
        rem /= 2.0;
    }
    while rem < 0.5 - 1e-4 {
        stages.push("atempo=0.5".to_string());
        rem /= 0.5;
    }
    stages.push(format!("atempo={rem:.4}"));
    stages.join(",")
}

/// Builds safe argv parameters for FFmpeg trim + playback speed export (zero shell interpolation).
pub fn build_trim_speed_args(
    input_path: &Path,
    output_path: &Path,
    start_sec: f64,
    end_sec: Option<f64>,
    speed_factor: f64,
    has_audio: bool,
) -> Vec<String> {
    let safe_start = if start_sec.is_finite() {
        start_sec.max(0.0)
    } else {
        0.0
    };
    let safe_speed = if speed_factor.is_finite() {
        speed_factor.clamp(0.25, 8.0)
    } else {
        1.0
    };
    let pts_expr = format!("setpts={:.4}*PTS", 1.0 / safe_speed);

    let mut args = vec![
        "-y".to_string(),
        "-ss".to_string(),
        format!("{safe_start:.3}"),
    ];
    if let Some(end) = end_sec {
        if end.is_finite() && end > safe_start + 0.05 {
            // Place `-t` BEFORE `-i` so it limits source input duration regardless of speed multiplier.
            args.push("-t".to_string());
            args.push(format!("{:.3}", end - safe_start));
        }
    }
    args.push("-protocol_whitelist".to_string());
    args.push("file,pipe".to_string());
    args.push("-i".to_string());
    args.push(safe_ffmpeg_local_path(input_path));
    args.push("-vf".to_string());
    args.push(pts_expr);
    args.push("-c:v".to_string());
    args.push("libx264".to_string());
    args.push("-preset".to_string());
    args.push("veryfast".to_string());
    args.push("-crf".to_string());
    args.push("21".to_string());

    if has_audio {
        if (safe_speed - 1.0).abs() > 0.01 {
            args.push("-af".to_string());
            args.push(build_atempo_filter_chain(safe_speed));
        }
        args.push("-c:a".to_string());
        args.push("aac".to_string());
        args.push("-b:a".to_string());
        args.push("128k".to_string());
    } else {
        args.push("-an".to_string());
    }

    args.push("-movflags".to_string());
    args.push("+faststart".to_string());
    args.push(safe_ffmpeg_local_path(output_path));
    args
}

/// Safely probes PATH, macOS Homebrew, and Windows Winget/Scoop/ProgramFiles for installed FFmpeg binaries.
pub fn detect_system_ffmpeg_candidates() -> Vec<FfmpegDetectedCandidate> {
    let mut raw_candidates: Vec<(PathBuf, &'static str)> = Vec::new();
    let bin_name = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                raw_candidates.push((candidate, "path"));
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        for p in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                raw_candidates.push((pb, "homebrew"));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let winget = PathBuf::from(&local_app)
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join("ffmpeg.exe");
            if winget.is_file() {
                raw_candidates.push((winget, "winget"));
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let scoop = PathBuf::from(&profile)
                .join("scoop")
                .join("shims")
                .join("ffmpeg.exe");
            if scoop.is_file() {
                raw_candidates.push((scoop, "winget"));
            }
        }
        for p in [
            r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
            r"C:\ffmpeg\bin\ffmpeg.exe",
        ] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                raw_candidates.push((pb, "winget"));
            }
        }
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut verified_list = Vec::new();
    for (path, source) in raw_candidates {
        let canonical = fs::canonicalize(&path).unwrap_or(path);
        let key = canonical.to_string_lossy().into_owned();
        if !seen.insert(key.clone()) {
            continue;
        }
        if let Some(ver) = probe_ffmpeg_version_with_timeout(&canonical, Duration::from_secs(2)) {
            verified_list.push(FfmpegDetectedCandidate {
                path: key,
                version_line: ver,
                source: source.to_string(),
            });
        }
    }
    verified_list
}

fn configure_hidden_command(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

/// Optional on-demand FFmpeg external binary plugin manager.
/// Core screenshot/pin/OCR/H.264/H.265/720p/cover/GIF features require ZERO FFmpeg.
/// Installing this user-managed child-process binary unlocks WebM (VP9), MOV, MP3 extraction,
/// video trimming/speed adjustment, and 2-pass palettegen GIF under strict LGPL process isolation.
#[derive(Debug, Clone)]
pub struct FfmpegPluginManager {
    plugin_dir: PathBuf,
}

impl FfmpegPluginManager {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            plugin_dir: app_data_dir.join("plugins").join("ffmpeg"),
        }
    }

    pub fn binary_path(&self) -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            self.plugin_dir.join("ffmpeg.exe")
        }
        #[cfg(not(target_os = "windows"))]
        {
            self.plugin_dir.join("ffmpeg")
        }
    }

    pub fn ffprobe_binary_path(&self) -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            self.plugin_dir.join("ffprobe.exe")
        }
        #[cfg(not(target_os = "windows"))]
        {
            self.plugin_dir.join("ffprobe")
        }
    }

    fn manifest_path(&self) -> PathBuf {
        self.plugin_dir.join("manifest.json")
    }

    pub fn get_status(&self) -> FfmpegPluginStatus {
        let manifest: Option<FfmpegPluginManifest> = fs::read_to_string(self.manifest_path())
            .ok()
            .and_then(|txt| serde_json::from_str(&txt).ok());

        // 1. Check user-enabled system FFmpeg path first if explicitly configured
        if let Some(m) = manifest.as_ref() {
            if m.source_kind == "system" && !m.system_path.is_empty() {
                let sys_bin = PathBuf::from(&m.system_path);
                if sys_bin.is_file() {
                    let version = probe_ffmpeg_version_with_timeout(&sys_bin, Duration::from_secs(2))
                        .unwrap_or_else(|| m.version.clone());
                    let actual_hash = compute_file_sha256_cached(&sys_bin).unwrap_or_default();
                    let verified = !m.sha256.is_empty()
                        && !actual_hash.is_empty()
                        && actual_hash.eq_ignore_ascii_case(&m.sha256);
                    return FfmpegPluginStatus {
                        installed: verified,
                        binary_path: m.system_path.clone(),
                        meets_min_version: is_ffmpeg_version_sufficient(&version),
                        min_version_required: FFMPEG_MIN_VERSION_LABEL.to_string(),
                        version,
                        sha256: actual_hash,
                        verified,
                        capabilities: if verified {
                            ffmpeg_capabilities()
                        } else {
                            Vec::new()
                        },
                        detected_system_candidates: if verified {
                            Vec::new()
                        } else {
                            detect_system_ffmpeg_candidates()
                        },
                        source_kind: "system".to_string(),
                    };
                }
            }
        }

        // 2. Check sandboxed SHA-256 verified plugin binary
        let bin = self.binary_path();
        if !bin.is_file() {
            return FfmpegPluginStatus {
                installed: false,
                binary_path: String::new(),
                version: String::new(),
                sha256: String::new(),
                verified: false,
                capabilities: Vec::new(),
                detected_system_candidates: detect_system_ffmpeg_candidates(),
                source_kind: "none".to_string(),
                meets_min_version: true,
                min_version_required: FFMPEG_MIN_VERSION_LABEL.to_string(),
            };
        }

        let actual_hash = compute_file_sha256_cached(&bin).unwrap_or_default();
        let verified = manifest
            .as_ref()
            .map(|m| m.verified && !m.sha256.is_empty() && m.sha256.eq_ignore_ascii_case(&actual_hash))
            .unwrap_or(false);

        let version = probe_ffmpeg_version_with_timeout(&bin, Duration::from_secs(2))
            .or_else(|| manifest.map(|m| m.version))
            .unwrap_or_else(|| "unknown".to_string());

        FfmpegPluginStatus {
            installed: true,
            binary_path: bin.to_string_lossy().into_owned(),
            meets_min_version: is_ffmpeg_version_sufficient(&version),
            min_version_required: FFMPEG_MIN_VERSION_LABEL.to_string(),
            version,
            sha256: actual_hash,
            verified,
            capabilities: if verified {
                ffmpeg_capabilities()
            } else {
                Vec::new()
            },
            detected_system_candidates: if verified {
                Vec::new()
            } else {
                detect_system_ffmpeg_candidates()
            },
            source_kind: if verified {
                "plugin".to_string()
            } else {
                "none".to_string()
            },
        }
    }

    /// Enables a user-approved system FFmpeg installation (PATH / Homebrew / Winget) after strict basename & version verification.
    pub fn enable_system_binary(&self, binary_path: &Path) -> MediaResult<FfmpegPluginStatus> {
        if is_unc_network_path(binary_path) {
            return Err(MediaError::Plugin(
                "出于安全考虑，不允许直接执行网络共享路径上的可执行文件".to_string(),
            ));
        }
        let fname = binary_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(fname.as_str(), "ffmpeg" | "ffmpeg.exe") {
            return Err(MediaError::Plugin(
                "请选择标准的 ffmpeg 可执行文件（文件名须为 ffmpeg 或 ffmpeg.exe）".to_string(),
            ));
        }
        if !binary_path.is_file() {
            return Err(MediaError::Plugin(format!(
                "指定的系统 FFmpeg 可执行文件不存在: {}",
                binary_path.display()
            )));
        }
        let canonical = fs::canonicalize(binary_path).unwrap_or_else(|_| binary_path.to_path_buf());
        if is_unc_network_path(&canonical) {
            return Err(MediaError::Plugin(
                "出于安全考虑，不允许直接执行指向网络共享路径的可执行文件".to_string(),
            ));
        }
        let version = probe_ffmpeg_version_with_timeout(&canonical, Duration::from_secs(2))
            .ok_or_else(|| {
                MediaError::Plugin("未能验证有效的 FFmpeg 可执行文件（-version 校验未通过）".to_string())
            })?;
        let sha256 = compute_file_sha256(&canonical)?;
        fs::create_dir_all(&self.plugin_dir)
            .map_err(|e| MediaError::Plugin(format!("create plugin dir failed: {e}")))?;

        let manifest = FfmpegPluginManifest {
            sha256,
            version,
            verified: true,
            source_kind: "system".to_string(),
            system_path: canonical.to_string_lossy().into_owned(),
        };
        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| MediaError::Plugin(e.to_string()))?;
        fs::write(self.manifest_path(), json)
            .map_err(|e| MediaError::Plugin(format!("write manifest failed: {e}")))?;
        Ok(self.get_status())
    }

    /// Installs a user-supplied FFmpeg binary into `<app_data>/plugins/ffmpeg/` with mandatory SHA-256 verification.
    pub fn install_from_local_path(
        &self,
        source_binary: &Path,
        expected_sha256: &str,
    ) -> MediaResult<FfmpegPluginStatus> {
        if !source_binary.is_file() {
            return Err(MediaError::Plugin(format!(
                "source FFmpeg binary does not exist: {}",
                source_binary.display()
            )));
        }

        let normalized_expected = expected_sha256.trim().to_ascii_lowercase();
        if normalized_expected.len() != 64
            || !normalized_expected.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(MediaError::Plugin(
                "expected SHA-256 must be a valid 64-character hex digest".to_string(),
            ));
        }

        let actual_sha256 = compute_file_sha256(source_binary)?;
        if actual_sha256 != normalized_expected {
            return Err(MediaError::Plugin(format!(
                "FFmpeg SHA-256 checksum mismatch (expected {normalized_expected}, got {actual_sha256})"
            )));
        }

        fs::create_dir_all(&self.plugin_dir)
            .map_err(|e| MediaError::Plugin(format!("create plugin dir failed: {e}")))?;

        let target = self.binary_path();
        let tmp_target = self.plugin_dir.join("ffmpeg.tmp");
        fs::copy(source_binary, &tmp_target)
            .map_err(|e| MediaError::Plugin(format!("copy plugin binary failed: {e}")))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o755);
            fs::set_permissions(&tmp_target, perms)
                .map_err(|e| MediaError::Plugin(format!("chmod +x failed: {e}")))?;
        }

        fs::rename(&tmp_target, &target)
            .map_err(|e| MediaError::Plugin(format!("activate plugin binary failed: {e}")))?;

        let version = probe_ffmpeg_version_with_timeout(&target, Duration::from_secs(2))
            .unwrap_or_else(|| "verified-custom".to_string());
        let manifest = FfmpegPluginManifest {
            sha256: actual_sha256,
            version,
            verified: true,
            source_kind: "plugin".to_string(),
            system_path: String::new(),
        };
        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| MediaError::Plugin(e.to_string()))?;
        fs::write(self.manifest_path(), json)
            .map_err(|e| MediaError::Plugin(format!("write manifest failed: {e}")))?;

        Ok(self.get_status())
    }

    /// Verifies and unpacks official FFmpeg (and sibling `ffprobe` when present) from downloaded
    /// ZIP archive(s) into `<app_data>/plugins/ffmpeg/`, rejecting zip-slip/symlinks/oversized
    /// entries and verifying `ffmpeg -version` before atomically activating the binary.
    pub fn install_from_archive_files(
        &self,
        primary_zip_path: &Path,
        expected_zip_sha256: Option<&str>,
        ffprobe_zip_path: Option<&Path>,
    ) -> MediaResult<FfmpegPluginStatus> {
        self.install_from_archive_files_with_probe(
            primary_zip_path,
            expected_zip_sha256,
            ffprobe_zip_path,
            true,
        )
    }

    fn install_from_archive_files_with_probe(
        &self,
        primary_zip_path: &Path,
        expected_zip_sha256: Option<&str>,
        ffprobe_zip_path: Option<&Path>,
        require_version_probe: bool,
    ) -> MediaResult<FfmpegPluginStatus> {
        if !primary_zip_path.is_file() {
            return Err(MediaError::Plugin(
                "已下载的 FFmpeg 压缩包不存在或已被清理".to_string(),
            ));
        }

        if let Some(expected_raw) = expected_zip_sha256 {
            let expected = parse_sha256_text(expected_raw).ok_or_else(|| {
                MediaError::Plugin("官方 SHA-256 校验值格式无效，已中止安装".to_string())
            })?;
            let actual = compute_file_sha256(primary_zip_path)?;
            if !actual.eq_ignore_ascii_case(&expected) {
                return Err(MediaError::Plugin(format!(
                    "FFmpeg 压缩包 SHA-256 完整性校验失败（期望 {expected}，实际 {actual}），已拒绝安装"
                )));
            }
        }

        fs::create_dir_all(&self.plugin_dir)
            .map_err(|e| MediaError::Plugin(format!("创建 FFmpeg 插件目录失败: {e}")))?;

        let ffmpeg_leaf = if cfg!(target_os = "windows") {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        let ffprobe_leaf = if cfg!(target_os = "windows") {
            "ffprobe.exe"
        } else {
            "ffprobe"
        };

        let tmp_ffmpeg = self.plugin_dir.join(format!("{ffmpeg_leaf}.tmp"));
        let tmp_ffprobe = self.plugin_dir.join(format!("{ffprobe_leaf}.tmp"));
        let _ = fs::remove_file(&tmp_ffmpeg);
        let _ = fs::remove_file(&tmp_ffprobe);

        let extracted_ffmpeg =
            extract_named_binary_from_zip(primary_zip_path, ffmpeg_leaf, &tmp_ffmpeg)?;
        if !extracted_ffmpeg {
            let _ = fs::remove_file(&tmp_ffmpeg);
            return Err(MediaError::Plugin(format!(
                "压缩包中未找到可执行的 {ffmpeg_leaf} 文件"
            )));
        }

        let mut extracted_ffprobe =
            extract_named_binary_from_zip(primary_zip_path, ffprobe_leaf, &tmp_ffprobe)?;
        if !extracted_ffprobe {
            if let Some(probe_zip) = ffprobe_zip_path {
                if probe_zip.is_file() {
                    extracted_ffprobe =
                        extract_named_binary_from_zip(probe_zip, ffprobe_leaf, &tmp_ffprobe)?;
                }
            }
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o755);
            if let Err(e) = fs::set_permissions(&tmp_ffmpeg, perms.clone()) {
                let _ = fs::remove_file(&tmp_ffmpeg);
                let _ = fs::remove_file(&tmp_ffprobe);
                return Err(MediaError::Plugin(format!("设置 ffmpeg 可执行权限失败: {e}")));
            }
            if extracted_ffprobe {
                let _ = fs::set_permissions(&tmp_ffprobe, perms);
            }
        }

        let probed_version = probe_ffmpeg_version_with_timeout(&tmp_ffmpeg, Duration::from_secs(5));
        let version = match probed_version {
            Some(v) => v,
            None if !require_version_probe => "verified-archive".to_string(),
            None => {
                let _ = fs::remove_file(&tmp_ffmpeg);
                let _ = fs::remove_file(&tmp_ffprobe);
                return Err(MediaError::Plugin(
                    "解压后的 FFmpeg 无法通过 -version 自检（可能与当前系统架构不匹配或被安全软件拦截）".to_string(),
                ));
            }
        };

        let target_ffmpeg = self.binary_path();
        if let Err(e) = replace_file_atomically(&tmp_ffmpeg, &target_ffmpeg) {
            let _ = fs::remove_file(&tmp_ffmpeg);
            let _ = fs::remove_file(&tmp_ffprobe);
            return Err(MediaError::Plugin(format!("激活 ffmpeg 可执行文件失败: {e}")));
        }

        if extracted_ffprobe {
            let target_ffprobe = self.ffprobe_binary_path();
            if replace_file_atomically(&tmp_ffprobe, &target_ffprobe).is_err() {
                let _ = fs::remove_file(&tmp_ffprobe);
            }
        } else {
            let _ = fs::remove_file(&tmp_ffprobe);
        }

        let actual_sha256 = compute_file_sha256(&target_ffmpeg)?;
        let manifest = FfmpegPluginManifest {
            sha256: actual_sha256,
            version,
            verified: true,
            source_kind: "plugin".to_string(),
            system_path: String::new(),
        };
        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| MediaError::Plugin(e.to_string()))?;
        fs::write(self.manifest_path(), json)
            .map_err(|e| MediaError::Plugin(format!("写入 FFmpeg 插件清单失败: {e}")))?;

        Ok(self.get_status())
    }

    pub fn uninstall(&self) -> MediaResult<()> {
        if self.plugin_dir.exists() {
            fs::remove_dir_all(&self.plugin_dir)
                .map_err(|e| MediaError::Plugin(format!("uninstall plugin failed: {e}")))?;
        }
        Ok(())
    }

    /// Fast verification of the configured plugin/system FFmpeg binary WITHOUT scanning PATH
    /// or spawning `-version` probes on every candidate.
    pub fn verify_configured_binary(&self) -> MediaResult<PathBuf> {
        let manifest: Option<FfmpegPluginManifest> = fs::read_to_string(self.manifest_path())
            .ok()
            .and_then(|txt| serde_json::from_str(&txt).ok());

        if let Some(m) = manifest.as_ref() {
            if m.source_kind == "system" && !m.system_path.is_empty() && m.verified && !m.sha256.is_empty() {
                let sys_bin = PathBuf::from(&m.system_path);
                if sys_bin.is_file() {
                    let actual_hash = compute_file_sha256_cached(&sys_bin).unwrap_or_default();
                    if m.sha256.eq_ignore_ascii_case(&actual_hash) {
                        return Ok(sys_bin);
                    }
                }
            }
        }

        let bin = self.binary_path();
        if bin.is_file() {
            if let Some(m) = manifest.as_ref() {
                if m.verified && !m.sha256.is_empty() {
                    let actual_hash = compute_file_sha256_cached(&bin).unwrap_or_default();
                    if m.sha256.eq_ignore_ascii_case(&actual_hash) {
                        return Ok(bin);
                    }
                }
            }
        }

        Err(MediaError::Plugin(
            "尚未安装或校验可选 FFmpeg 插件，请在「设置 -> 可选 FFmpeg 扩展」中完成安装".to_string(),
        ))
    }

    /// Lightweight boolean check for fallback routing without scanning system PATH candidates.
    pub fn is_verified_fast(&self) -> bool {
        self.verify_configured_binary().is_ok()
    }

    fn require_verified_binary(&self) -> MediaResult<PathBuf> {
        self.verify_configured_binary()
    }

    pub fn transcode_advanced(
        &self,
        input_path: &Path,
        output_path: &Path,
        profile: VideoTranscodeProfile,
    ) -> MediaResult<PathBuf> {
        let bin = self.require_verified_binary()?;
        let mut cmd = Command::new(&bin);
        configure_hidden_command(&mut cmd);
        cmd.args(["-y", "-protocol_whitelist", "file,pipe", "-i"])
            .arg(safe_ffmpeg_local_path(input_path));

        match profile {
            VideoTranscodeProfile::FfmpegWebmVp9 => {
                cmd.args(["-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-c:a", "libopus"]);
            }
            VideoTranscodeProfile::FfmpegAudioMp3 => {
                cmd.args(["-vn", "-c:a", "libmp3lame", "-b:a", "192k"]);
            }
            VideoTranscodeProfile::Compact720pH264 => {
                cmd.args([
                    "-vf",
                    "scale=-2:min(720\\,ih)",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-crf",
                    "24",
                    "-movflags",
                    "+faststart",
                ]);
            }
            VideoTranscodeProfile::Target5MbH264 => {
                cmd.args([
                    "-vf",
                    "scale=-2:min(720\\,ih)",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-b:v",
                    "900k",
                    "-maxrate",
                    "1200k",
                    "-bufsize",
                    "1800k",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "96k",
                    "-movflags",
                    "+faststart",
                ]);
            }
            VideoTranscodeProfile::Target10MbH264 => {
                cmd.args([
                    "-vf",
                    "scale=-2:min(900\\,ih)",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-b:v",
                    "1800k",
                    "-maxrate",
                    "2400k",
                    "-bufsize",
                    "3600k",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "128k",
                    "-movflags",
                    "+faststart",
                ]);
            }
            VideoTranscodeProfile::Hevc1080pH265 => {
                cmd.args([
                    "-vf",
                    "scale=-2:min(1080\\,ih)",
                    "-c:v",
                    "libx265",
                    "-crf",
                    "26",
                    "-tag:v",
                    "hvc1",
                    "-movflags",
                    "+faststart",
                ]);
            }
            VideoTranscodeProfile::Balanced1080pH264 => {
                cmd.args([
                    "-vf",
                    "scale=-2:min(1080\\,ih)",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "fast",
                    "-crf",
                    "20",
                    "-movflags",
                    "+faststart",
                ]);
            }
        }

        cmd.arg(safe_ffmpeg_local_path(output_path));
        let output = cmd
            .output()
            .map_err(|e| MediaError::Plugin(format!("failed to launch ffmpeg: {e}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let lower = stderr.to_ascii_lowercase();
            if profile == VideoTranscodeProfile::FfmpegAudioMp3
                && (lower.contains("does not contain any stream")
                    || lower.contains("matches no streams"))
            {
                return Err(MediaError::Plugin(
                    "该录屏文件不包含音频轨道，无法提取 MP3 音频".to_string(),
                ));
            }
            return Err(MediaError::Plugin(format!(
                "ffmpeg exited with {}: {}",
                output.status,
                stderr.lines().next_back().unwrap_or("unknown error")
            )));
        }
        Ok(output_path.to_path_buf())
    }

    pub fn trim_and_speed_video(
        &self,
        input_path: &Path,
        output_path: &Path,
        start_sec: f64,
        end_sec: Option<f64>,
        speed_factor: f64,
        has_audio: bool,
    ) -> MediaResult<PathBuf> {
        let bin = self.require_verified_binary()?;
        let args = build_trim_speed_args(
            input_path,
            output_path,
            start_sec,
            end_sec,
            speed_factor,
            has_audio,
        );

        let mut cmd = Command::new(&bin);
        configure_hidden_command(&mut cmd);
        cmd.args(args);

        let output = cmd
            .output()
            .map_err(|e| MediaError::Plugin(format!("failed to launch ffmpeg trim: {e}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(MediaError::Plugin(format!(
                "ffmpeg 裁剪/变速导出失败: {}",
                stderr.lines().next_back().unwrap_or("unknown error")
            )));
        }
        Ok(output_path.to_path_buf())
    }
}

fn replace_file_atomically(tmp_path: &Path, dst_path: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    if dst_path.exists() {
        let _ = fs::remove_file(dst_path);
    }
    fs::rename(tmp_path, dst_path)
}

fn is_safe_zip_entry_path(raw_name: &str) -> bool {
    if raw_name.is_empty() || raw_name.contains('\0') {
        return false;
    }
    let normalized = raw_name.replace('\\', "/");
    if normalized.starts_with('/') {
        return false;
    }
    let path = Path::new(&normalized);
    let mut has_normal = false;
    for comp in path.components() {
        match comp {
            Component::Normal(_) => has_normal = true,
            _ => return false,
        }
    }
    has_normal
}

fn extract_named_binary_from_zip(
    zip_path: &Path,
    target_leaf: &str,
    dst_tmp_path: &Path,
) -> MediaResult<bool> {
    let file = fs::File::open(zip_path)
        .map_err(|e| MediaError::Plugin(format!("打开 FFmpeg 压缩包失败: {e}")))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| MediaError::Plugin(format!("解析 FFmpeg ZIP 压缩包失败: {e}")))?;

    let mut chosen_index: Option<usize> = None;
    let mut chosen_is_bin_dir = false;
    for idx in 0..archive.len() {
        let entry = archive
            .by_index(idx)
            .map_err(|e| MediaError::Plugin(format!("读取压缩包条目失败: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        // Reject symbolic links inside ZIP archives
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                continue;
            }
        }
        let name = entry.name();
        if !is_safe_zip_entry_path(name) {
            continue;
        }
        let normalized = name.replace('\\', "/");
        let leaf = normalized.rsplit('/').next().unwrap_or("");
        if !leaf.eq_ignore_ascii_case(target_leaf) {
            continue;
        }
        if entry.size() > MAX_FFMPEG_EXTRACTED_BINARY_BYTES {
            return Err(MediaError::Plugin(format!(
                "压缩包中的 {target_leaf} 解压体积超过安全上限"
            )));
        }
        let in_bin = normalized.to_ascii_lowercase().contains("/bin/")
            || normalized.eq_ignore_ascii_case(target_leaf);
        if chosen_index.is_none() || (in_bin && !chosen_is_bin_dir) {
            chosen_index = Some(idx);
            chosen_is_bin_dir = in_bin;
        }
    }

    let Some(idx) = chosen_index else {
        return Ok(false);
    };

    let entry = archive
        .by_index(idx)
        .map_err(|e| MediaError::Plugin(format!("读取 {target_leaf} 条目失败: {e}")))?;
    let mut out = fs::File::create(dst_tmp_path)
        .map_err(|e| MediaError::Plugin(format!("创建解压目标文件失败: {e}")))?;
    let mut limited = entry.take(MAX_FFMPEG_EXTRACTED_BINARY_BYTES + 1);
    let copied = io::copy(&mut limited, &mut out)
        .map_err(|e| MediaError::Plugin(format!("解压 {target_leaf} 失败: {e}")))?;
    if copied == 0 || copied > MAX_FFMPEG_EXTRACTED_BINARY_BYTES {
        let _ = fs::remove_file(dst_tmp_path);
        return Err(MediaError::Plugin(format!(
            "解压后的 {target_leaf} 体积异常（{copied} 字节），已拒绝"
        )));
    }
    Ok(true)
}

pub fn compute_file_sha256(path: &Path) -> MediaResult<String> {
    let mut file = fs::File::open(path)
        .map_err(|e| MediaError::Plugin(format!("open '{}' failed: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| MediaError::Plugin(format!("read '{}' failed: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

fn probe_ffmpeg_version_with_timeout(bin: &Path, timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(bin);
    configure_hidden_command(&mut cmd);
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd.spawn().ok()?;
    // Drain stdout concurrently so >4 KiB `--configuration` banners never deadlock the Windows
    // anonymous pipe buffer before the child exits.
    let stdout_reader = child.stdout.take().map(|out| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.take(64 * 1024).read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let buf = stdout_reader
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                if !status.success() {
                    return None;
                }
                return parse_ffmpeg_version_output(&buf);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(h) = stdout_reader {
                        let _ = h.join();
                    }
                    return None;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stdout_reader {
                    let _ = h.join();
                }
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_plugin_rejects_bad_sha256_and_verifies_valid_install_uninstall() {
        let base = std::env::temp_dir().join(format!("pinshot_ff_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&base).expect("mkdir");
        let fake_bin = base.join("fake_ffmpeg.bin");
        fs::write(&fake_bin, b"PINSHOT_TEST_BINARY_PAYLOAD").expect("write");
        let real_hash = compute_file_sha256(&fake_bin).expect("hash");

        let mgr = FfmpegPluginManager::new(&base);
        assert!(!mgr.get_status().installed);

        // Wrong hash MUST be rejected
        let bad = mgr.install_from_local_path(&fake_bin, &"0".repeat(64));
        assert!(bad.is_err());
        assert!(!mgr.get_status().installed);

        // Exact SHA-256 succeeds and marks verified=true
        let st = mgr
            .install_from_local_path(&fake_bin, &real_hash)
            .expect("verified install");
        assert!(st.installed);
        assert!(st.verified);
        assert!(mgr.is_verified_fast());
        assert_eq!(mgr.verify_configured_binary().expect("fast path"), mgr.binary_path());
        assert_eq!(st.sha256, real_hash);
        assert!(st.capabilities.iter().any(|c| c == "webm_vp9"));

        // Tampering with installed binary invalidates verification immediately
        fs::write(mgr.binary_path(), b"TAMPERED_BYTES").expect("tamper");
        assert!(!mgr.is_verified_fast());
        let tampered = mgr.get_status();
        assert!(tampered.installed);
        assert!(!tampered.verified);

        mgr.uninstall().expect("uninstall");
        assert!(!mgr.get_status().installed);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn ffmpeg_version_parser_and_trim_speed_args_are_safe_and_accurate() {
        assert_eq!(
            parse_ffmpeg_version_output("ffmpeg version 7.1 Copyright (c) 2000-2024\nbuilt with clang"),
            Some("ffmpeg version 7.1 Copyright (c) 2000-2024".to_string())
        );
        assert_eq!(parse_ffmpeg_version_output("not-ffmpeg 1.0"), None);
        assert_eq!(build_atempo_filter_chain(1.5), "atempo=1.5000");
        assert_eq!(build_atempo_filter_chain(4.0), "atempo=2.0,atempo=2.0000");
        assert_eq!(build_atempo_filter_chain(0.25), "atempo=0.5,atempo=0.5000");

        let args_audio = build_trim_speed_args(
            Path::new("/tmp/in.mp4"),
            Path::new("/tmp/out.mp4"),
            1.5,
            Some(6.5),
            1.5,
            true,
        );
        let ss_pos = args_audio.iter().position(|a| a == "-ss").expect("-ss");
        let t_pos = args_audio.iter().position(|a| a == "-t").expect("-t");
        let i_pos = args_audio.iter().position(|a| a == "-i").expect("-i");
        assert!(ss_pos < t_pos && t_pos < i_pos, "-t must precede -i for speed-safe input trim");
        assert!(args_audio.contains(&"1.500".to_string()));
        assert!(args_audio.contains(&"5.000".to_string()));
        assert!(args_audio.contains(&"-af".to_string()));
        assert!(args_audio.contains(&"atempo=1.5000".to_string()));
        assert!(!args_audio.contains(&"-an".to_string()));

        let args_silent = build_trim_speed_args(
            Path::new("/tmp/in.mp4"),
            Path::new("/tmp/out.mp4"),
            0.0,
            None,
            2.0,
            false,
        );
        assert!(args_silent.contains(&"-an".to_string()));
        assert!(!args_silent.contains(&"-af".to_string()));
    }

    #[test]
    fn ffmpeg_semver_and_official_download_plan_work() {
        assert_eq!(parse_ffmpeg_semver("ffmpeg version 7.1 Copyright"), Some((7, 1)));
        assert_eq!(
            parse_ffmpeg_semver("ffmpeg version 9.1-essentials_build-www.gyan.dev"),
            Some((9, 1))
        );
        assert_eq!(parse_ffmpeg_semver("ffmpeg version n6.1.1-3ubuntu5"), Some((6, 1)));
        assert_eq!(parse_ffmpeg_semver("ffmpeg version 4.4.2-0ubuntu0.22.04.1"), Some((4, 4)));
        assert_eq!(parse_ffmpeg_semver("ffmpeg version N-117234-g12345678"), None);
        assert!(is_ffmpeg_version_sufficient("ffmpeg version 5.0 Copyright"));
        assert!(is_ffmpeg_version_sufficient("ffmpeg version 9.1-essentials_build"));
        assert!(is_ffmpeg_version_sufficient("ffmpeg version N-117234-g12345678"));
        assert!(!is_ffmpeg_version_sufficient("ffmpeg version 4.4.2 Copyright"));
        assert!(!is_ffmpeg_version_sufficient("ffmpeg version 3.4 Copyright"));

        assert_eq!(
            parse_sha256_text("B9BBBB3ACECE000CBEEC994F856649354E52C773807841E78908374B24D658FD  ffmpeg.zip"),
            Some("b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd".to_string())
        );
        assert_eq!(parse_sha256_text("not-a-hash"), None);

        let plan = current_official_ffmpeg_download_plan();
        assert_eq!(plan.guide.official_site_url, "https://ffmpeg.org/download.html");
        assert_eq!(plan.guide.min_version, "5.0");
        assert!(plan.guide.platform_builds_url.starts_with("https://"));
        assert!(!plan.guide.platform_builds_url.contains("github.com"));
        assert!(!plan.primary_zip_url.contains("github.com"));
        if plan.guide.auto_download_supported {
            assert!(plan.primary_zip_url.starts_with("https://"));
        }
    }

    #[test]
    fn ffmpeg_archive_installer_verifies_sha256_extracts_binaries_and_blocks_zip_slip() {
        use std::io::Write as _;

        let base = std::env::temp_dir().join(format!(
            "pinshot_ff_zip_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&base).expect("mkdir");
        let zip_path = base.join("ffmpeg-release.zip");
        let ffmpeg_name = if cfg!(target_os = "windows") {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        let ffprobe_name = if cfg!(target_os = "windows") {
            "ffprobe.exe"
        } else {
            "ffprobe"
        };

        {
            let f = fs::File::create(&zip_path).expect("create zip");
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../../escape.txt", opts).expect("zip slip entry");
            zw.write_all(b"evil").expect("write evil");
            zw.start_file(format!("ffmpeg-9.1-essentials/bin/{ffmpeg_name}"), opts)
                .expect("ffmpeg entry");
            zw.write_all(b"FAKE_FFMPEG_BINARY_BYTES").expect("write ffmpeg");
            zw.start_file(format!("ffmpeg-9.1-essentials/bin/{ffprobe_name}"), opts)
                .expect("ffprobe entry");
            zw.write_all(b"FAKE_FFPROBE_BINARY_BYTES").expect("write ffprobe");
            zw.finish().expect("finish zip");
        }

        let real_zip_sha = compute_file_sha256(&zip_path).expect("zip sha");
        let mgr = FfmpegPluginManager::new(&base);

        // Bad SHA-256 MUST be rejected before extraction
        let bad = mgr.install_from_archive_files_with_probe(
            &zip_path,
            Some(&"0".repeat(64)),
            None,
            false,
        );
        assert!(bad.is_err());
        assert!(!mgr.binary_path().exists());

        // Valid SHA-256 extracts both ffmpeg and ffprobe safely and ignores traversal entries
        let st = mgr
            .install_from_archive_files_with_probe(&zip_path, Some(&real_zip_sha), None, false)
            .expect("valid archive install");
        assert!(st.installed);
        assert!(st.verified);
        assert_eq!(st.source_kind, "plugin");
        assert_eq!(fs::read(mgr.binary_path()).expect("read ffmpeg"), b"FAKE_FFMPEG_BINARY_BYTES");
        assert_eq!(
            fs::read(mgr.ffprobe_binary_path()).expect("read ffprobe"),
            b"FAKE_FFPROBE_BINARY_BYTES"
        );
        assert!(!base.join("escape.txt").exists());

        let _ = fs::remove_dir_all(&base);
    }
}
