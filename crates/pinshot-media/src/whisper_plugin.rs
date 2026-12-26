//! Local offline `whisper.cpp` binary & GGML model manager + chunked real-time transcription runner.
//! Strictly follows PinShot's lightweight installer architecture: zero models bundled in installer;
//! users detect system `whisper-cli` or install on-demand into `<app_data>/plugins/whisper/`.

use crate::ffmpeg_plugin::{compute_file_sha256, compute_file_sha256_cached, is_unc_network_path};
use crate::native_engine::{MediaError, MediaResult};
use pinshot_core::{parse_subtitle_text, BilingualSubtitleCue};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperBinaryDownloadPlan {
    pub version_tag: String,
    pub primary_url: String,
    pub mirror_url: String,
    pub expected_sha256: String,
    pub estimated_size_bytes: u64,
    pub auto_download_supported: bool,
    pub manual_hint: String,
}

/// Official pinned prebuilt `whisper.cpp` CLI runtime archives (includes `whisper-cli.exe` + all
/// required companion DLLs) with SHA-256 integrity digests.
pub fn official_whisper_binary_download_plan() -> WhisperBinaryDownloadPlan {
    const TAG: &str = "b5907";
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        const UPSTREAM: &str =
            "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip";
        WhisperBinaryDownloadPlan {
            version_tag: TAG.to_string(),
            primary_url: UPSTREAM.to_string(),
            mirror_url: format!("https://ghfast.top/{UPSTREAM}"),
            expected_sha256: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b"
                .to_string(),
            estimated_size_bytes: 9_168_428,
            auto_download_supported: true,
            manual_hint: "下载任意离线语音包时将自动完成后台配置，无需手动操作。".to_string(),
        }
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        const UPSTREAM: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-win-cpu-arm64.zip";
        WhisperBinaryDownloadPlan {
            version_tag: TAG.to_string(),
            primary_url: UPSTREAM.to_string(),
            mirror_url: format!("https://ghfast.top/{UPSTREAM}"),
            expected_sha256: "4e522946827dcbc517d3cd7ee8d6cfe760e8143076924ac8513622694aa3ccfd"
                .to_string(),
            estimated_size_bytes: 4_379_517,
            auto_download_supported: true,
            manual_hint: "下载任意离线语音包时将自动完成后台配置，无需手动操作。".to_string(),
        }
    }
    #[cfg(not(all(
        target_os = "windows",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    {
        WhisperBinaryDownloadPlan {
            version_tag: TAG.to_string(),
            primary_url: String::new(),
            mirror_url: String::new(),
            expected_sha256: String::new(),
            estimated_size_bytes: 0,
            auto_download_supported: false,
            manual_hint: "如自动配置未完成，可在高级选项中重新检测或导入本地离线语音组件。".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WhisperModelSpec {
    pub id: String,
    pub label: String,
    pub filename: String,
    pub size_mb: u32,
    pub recommended_for: String,
    pub download_url: String,
    pub mirror_url: String,
    pub installed: bool,
    pub local_path: String,
    pub actual_size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WhisperDetectedCandidate {
    pub path: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WhisperEngineStatus {
    pub binary_installed: bool,
    pub binary_path: String,
    pub source_kind: String, // "system" | "plugin" | "none"
    pub active_model_id: String,
    pub active_model_path: String,
    pub detected_binaries: Vec<WhisperDetectedCandidate>,
    pub models: Vec<WhisperModelSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct WhisperManifest {
    source_kind: String,
    binary_path: String,
    sha256: String,
    active_model_id: String,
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

/// Official GGML Whisper models with HuggingFace + China-friendly mirror endpoints.
pub fn canonical_whisper_models() -> Vec<WhisperModelSpec> {
    const HF_BASE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";
    const MIRROR_BASE: &str = "https://hf-mirror.com/ggerganov/whisper.cpp/resolve/main";
    vec![
        WhisperModelSpec {
            id: "tiny".into(),
            label: "极速轻量包".into(),
            filename: "ggml-tiny.bin".into(),
            size_mb: 75,
            recommended_for: "体积小巧、响应极快，适合轻薄本实时预览与清晰网课".into(),
            download_url: format!("{HF_BASE}/ggml-tiny.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-tiny.bin"),
            ..Default::default()
        },
        WhisperModelSpec {
            id: "base".into(),
            label: "标准均衡包".into(),
            filename: "ggml-base.bin".into(),
            size_mb: 142,
            recommended_for: "速度与准确度均衡，日常实时歌词、播客与网课双语字幕首选".into(),
            download_url: format!("{HF_BASE}/ggml-base.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-base.bin"),
            ..Default::default()
        },
        WhisperModelSpec {
            id: "small".into(),
            label: "高清精准包".into(),
            filename: "ggml-small.bin".into(),
            size_mb: 466,
            recommended_for: "准确度更高，适合中英混说、动漫剧集与专业术语课程".into(),
            download_url: format!("{HF_BASE}/ggml-small.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-small.bin"),
            ..Default::default()
        },
        WhisperModelSpec {
            id: "large-v3-turbo-q5_0".into(),
            label: "旗舰高精包".into(),
            filename: "ggml-large-v3-turbo-q5_0.bin".into(),
            size_mb: 547,
            recommended_for: "复杂口音、影视对白与高要求场景首选，准确度出众且流畅".into(),
            download_url: format!("{HF_BASE}/ggml-large-v3-turbo-q5_0.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-large-v3-turbo-q5_0.bin"),
            ..Default::default()
        },
        WhisperModelSpec {
            id: "medium".into(),
            label: "专业精听包".into(),
            filename: "ggml-medium.bin".into(),
            size_mb: 1530,
            recommended_for: "适合长片电影离线精听与最高准确度字幕制作".into(),
            download_url: format!("{HF_BASE}/ggml-medium.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-medium.bin"),
            ..Default::default()
        },
    ]
}

fn candidate_binary_names() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        &["whisper-cli.exe", "whisper-cpp.exe", "whisper.exe"]
    }
    #[cfg(not(target_os = "windows"))]
    {
        &["whisper-cli", "whisper-cpp", "whisper"]
    }
}

/// Probes PATH / Homebrew / Winget / Scoop for an existing `whisper-cli` binary.
pub fn detect_system_whisper_candidates() -> Vec<WhisperDetectedCandidate> {
    let mut raw: Vec<(PathBuf, &'static str)> = Vec::new();
    let names = candidate_binary_names();

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    raw.push((p, "path"));
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
            for name in names {
                let p = PathBuf::from(dir).join(name);
                if p.is_file() {
                    raw.push((p, "homebrew"));
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            for name in names {
                let p = PathBuf::from(&local_app)
                    .join("Microsoft")
                    .join("WinGet")
                    .join("Links")
                    .join(name);
                if p.is_file() {
                    raw.push((p, "winget"));
                }
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            for name in names {
                let p = PathBuf::from(&profile).join("scoop").join("shims").join(name);
                if p.is_file() {
                    raw.push((p, "scoop"));
                }
            }
        }
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (p, src) in raw {
        let canonical = fs::canonicalize(&p).unwrap_or(p);
        let key = canonical.to_string_lossy().into_owned();
        if seen.insert(key.clone()) && probe_whisper_help(&canonical, Duration::from_secs(2)) {
            out.push(WhisperDetectedCandidate {
                path: key,
                source: src.to_string(),
            });
        }
    }
    out
}

fn probe_whisper_help(bin: &Path, timeout: Duration) -> bool {
    let mut cmd = Command::new(bin);
    configure_hidden_command(&mut cmd);
    cmd.arg("--help")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let Ok(mut child) = cmd.spawn() else {
        return false;
    };
    // Drain stdout and stderr concurrently so large `--help` output never fills Windows' 4 KiB
    // anonymous pipe buffer and deadlocks the child before exit.
    let out_reader = child.stdout.take().map(|out| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.take(64 * 1024).read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    });
    let err_reader = child.stderr.take().map(|err| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.take(64 * 1024).read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout_txt = out_reader.and_then(|h| h.join().ok()).unwrap_or_default();
                let stderr_txt = err_reader.and_then(|h| h.join().ok()).unwrap_or_default();
                if !status.success() {
                    return false;
                }
                let combined = format!("{stdout_txt}\n{stderr_txt}").to_ascii_lowercase();
                return combined.contains("whisper")
                    || (combined.contains("--model") && combined.contains("--language"));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(h) = out_reader {
                        let _ = h.join();
                    }
                    if let Some(h) = err_reader {
                        let _ = h.join();
                    }
                    return false;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = out_reader {
                    let _ = h.join();
                }
                if let Some(h) = err_reader {
                    let _ = h.join();
                }
                return false;
            }
        }
    }
}

/// Runs a subprocess with `stdin(null)`, bounded stderr capture, cooperative cancellation, and
/// a hard timeout — killing and reaping the child immediately on cancel or timeout.
fn run_cancelable_command(
    cmd: &mut Command,
    cancel_flag: Option<&std::sync::atomic::AtomicBool>,
    timeout: Duration,
    label: &str,
) -> MediaResult<(bool, String)> {
    use std::sync::atomic::Ordering;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| MediaError::Plugin(format!("{label}: {e}")))?;
    let err_reader = child.stderr.take().map(|err| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.take(64 * 1024).read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    });
    let deadline = Instant::now() + timeout;
    loop {
        if cancel_flag.is_some_and(|f| f.load(Ordering::SeqCst)) {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = err_reader {
                let _ = h.join();
            }
            return Err(MediaError::Plugin("任务已取消".to_string()));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let stderr_txt = err_reader.and_then(|h| h.join().ok()).unwrap_or_default();
                return Ok((status.success(), stderr_txt));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(h) = err_reader {
                        let _ = h.join();
                    }
                    return Err(MediaError::Plugin(format!("{label}: 执行超时")));
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = err_reader {
                    let _ = h.join();
                }
                return Err(MediaError::Plugin(format!("{label}: {e}")));
            }
        }
    }
}

struct TempFileCleanup(Vec<PathBuf>);

impl Drop for TempFileCleanup {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = fs::remove_file(p);
        }
    }
}

fn sanitize_whisper_language(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "auto" {
        return "auto".to_string();
    }
    if (2..=3).contains(&trimmed.len()) && trimmed.bytes().all(|b| b.is_ascii_lowercase()) {
        trimmed
    } else {
        "auto".to_string()
    }
}

fn is_whisper_noise_text(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "[blank_audio]"
            | "(blank audio)"
            | "[music]"
            | "(music)"
            | "[applause]"
            | "(applause)"
            | "[silence]"
            | "(silence)"
            | "[laughter]"
            | "(laughter)"
            | "[音乐]"
            | "（音乐）"
            | "[掌声]"
            | "[♪]"
            | "♪"
            | "♫"
            | "♪♪"
            | "♪ ♪"
    ) {
        return true;
    }
    // Pure musical note / punctuation noise
    t.chars().all(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '♪' | '♫' | '♬' | '♩' | '.' | ',' | '-' | '_' | '*' | '~' | '[' | ']' | '(' | ')'
            )
    })
}

fn parse_whisper_hms_ms(raw: &str) -> Option<u64> {
    let cleaned = raw.trim().replace(',', ".");
    let parts: Vec<&str> = cleaned.split(':').collect();
    let (h, m, s_part) = match parts.as_slice() {
        [hh, mm, ss] => (
            hh.trim().parse::<u64>().ok()?,
            mm.trim().parse::<u64>().ok()?,
            *ss,
        ),
        [mm, ss] => (0u64, mm.trim().parse::<u64>().ok()?, *ss),
        _ => return None,
    };
    let (sec_i, ms_i) = if let Some((s, frac)) = s_part.split_once('.') {
        let sec = s.trim().parse::<u64>().ok()?;
        let frac_t = frac.trim();
        let ms = match frac_t.len() {
            0 => 0,
            1 => frac_t.parse::<u64>().ok()? * 100,
            2 => frac_t.parse::<u64>().ok()? * 10,
            _ => frac_t[..3].parse::<u64>().ok()?,
        };
        (sec, ms)
    } else {
        (s_part.trim().parse::<u64>().ok()?, 0)
    };
    Some(((h * 3600 + m * 60 + sec_i) * 1000).saturating_add(ms_i))
}

/// Parses a single real-time stdout line from `whisper-cli`:
/// `[00:00:00.000 --> 00:00:04.200]   I don't wanna`
pub fn parse_whisper_stdout_segment_line(line: &str) -> Option<BilingualSubtitleCue> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let close_idx = trimmed.find(']')?;
    let ts_part = &trimmed[1..close_idx];
    let (from_s, to_s) = ts_part.split_once("-->")?;
    let start_ms = parse_whisper_hms_ms(from_s)?;
    let end_ms = parse_whisper_hms_ms(to_s)?.max(start_ms + 250);
    let text = trimmed[(close_idx + 1)..].trim();
    if is_whisper_noise_text(text) {
        return None;
    }
    Some(BilingualSubtitleCue {
        id: format!("wh_{start_ms}"),
        start_ms,
        end_ms,
        primary_text: text.to_string(),
        secondary_text: String::new(),
        style_name: "Whisper".to_string(),
        alignment: 2,
        speaker: String::new(),
    })
}

/// Returns the optimal CPU worker thread count for `whisper-cli` (avoids whisper.cpp's 4-thread
/// default bottleneck while preventing hyperthreading thrashing on high-core CPUs).
pub fn optimal_whisper_threads() -> usize {
    let logical = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    if logical <= 4 {
        logical.max(2)
    } else if logical <= 8 {
        logical
    } else {
        // Prefer physical-core sweet spot up to 12 threads
        (logical * 3 / 4).clamp(6, 12)
    }
}

/// Computes a right-sized `--audio-ctx` value for short WAV clips (< 27s) so Whisper skips encoding
/// trailing silence frames (2x-3x faster startup latency on first priority window).
pub fn compute_whisper_audio_ctx(duration_sec: f64) -> Option<u32> {
    if !duration_sec.is_finite() || duration_sec <= 0.0 || duration_sec >= 27.0 {
        return None;
    }
    let raw = ((duration_sec / 30.0) * 1500.0).ceil() as u32 + 64;
    let aligned = raw.div_ceil(64) * 64;
    Some(aligned.clamp(256, 1500))
}

#[derive(Debug, Clone)]
pub struct WhisperTranscribeOptions {
    pub is_music: bool,
    pub audio_ctx_override: Option<u32>,
    pub threads: usize,
    pub max_line_chars: u32,
    pub initial_prompt: Option<String>,
}

impl Default for WhisperTranscribeOptions {
    fn default() -> Self {
        Self {
            is_music: false,
            audio_ctx_override: None,
            threads: optimal_whisper_threads(),
            max_line_chars: 72,
            initial_prompt: None,
        }
    }
}

/// Parses `whisper-cli -oj` JSON transcription payloads into normalized subtitle cues.
pub fn parse_whisper_json_output(raw_json: &str) -> Result<Vec<BilingualSubtitleCue>, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析离线语音识别结果失败: {e}"))?;
    let Some(list) = parsed.get("transcription").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut cues = Vec::new();
    for (idx, item) in list.iter().enumerate() {
        let text = item
            .get("text")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if is_whisper_noise_text(text) {
            continue;
        }
        let start_ms = item
            .pointer("/offsets/from")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let end_ms = item
            .pointer("/offsets/to")
            .and_then(|v| v.as_u64())
            .unwrap_or(start_ms + 2500)
            .max(start_ms + 250);
        cues.push(BilingualSubtitleCue {
            id: format!("wh_seg_{idx}"),
            start_ms,
            end_ms,
            primary_text: text.to_string(),
            secondary_text: String::new(),
            style_name: "Whisper".to_string(),
            alignment: 2,
            speaker: String::new(),
        });
    }
    Ok(cues)
}

#[derive(Debug, Clone)]
pub struct WhisperPluginManager {
    plugin_dir: PathBuf,
    models_dir: PathBuf,
}

impl WhisperPluginManager {
    pub fn new(app_data_dir: &Path) -> Self {
        let base = app_data_dir.join("plugins").join("whisper");
        Self {
            models_dir: base.join("models"),
            plugin_dir: base,
        }
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn plugin_dir(&self) -> &Path {
        &self.plugin_dir
    }

    pub fn plugin_bin_dir(&self) -> PathBuf {
        self.plugin_dir.join("bin")
    }

    pub fn plugin_binary_path(&self) -> PathBuf {
        #[cfg(target_os = "windows")]
        let exe_name = "whisper-cli.exe";
        #[cfg(not(target_os = "windows"))]
        let exe_name = "whisper-cli";

        let preferred = self.plugin_bin_dir().join(exe_name);
        if preferred.is_file() {
            return preferred;
        }
        let legacy = self.plugin_dir.join(exe_name);
        if legacy.is_file() {
            return legacy;
        }
        preferred
    }

    fn manifest_path(&self) -> PathBuf {
        self.plugin_dir.join("manifest.json")
    }

    fn read_manifest(&self) -> WhisperManifest {
        fs::read_to_string(self.manifest_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn write_manifest(&self, manifest: &WhisperManifest) -> MediaResult<()> {
        fs::create_dir_all(&self.plugin_dir)
            .map_err(|e| MediaError::Plugin(format!("创建离线语音插件目录失败: {e}")))?;
        let json = serde_json::to_string_pretty(manifest)
            .map_err(|e| MediaError::Plugin(e.to_string()))?;
        fs::write(self.manifest_path(), json)
            .map_err(|e| MediaError::Plugin(format!("保存离线语音插件清单失败: {e}")))?;
        Ok(())
    }

    pub fn model_file_path(&self, model_id: &str) -> Option<PathBuf> {
        canonical_whisper_models()
            .into_iter()
            .find(|m| m.id == model_id)
            .map(|m| self.models_dir.join(m.filename))
    }

    pub fn get_status(&self) -> WhisperEngineStatus {
        let manifest = self.read_manifest();

        // Keep `binary_installed` strictly aligned with `resolve_configured_binary()` so the UI
        // never displays "Ready" for an unpinned PATH candidate or a modified/stale SHA-256 hash.
        let (binary_installed, binary_path, source_kind) = if !manifest.binary_path.is_empty()
            && Path::new(&manifest.binary_path).is_file()
        {
            let bin = Path::new(&manifest.binary_path);
            let verified = !manifest.sha256.is_empty()
                && compute_file_sha256_cached(bin)
                    .map(|actual| actual.eq_ignore_ascii_case(&manifest.sha256))
                    .unwrap_or(false);
            (
                verified,
                manifest.binary_path.clone(),
                if manifest.source_kind.is_empty() {
                    "system".to_string()
                } else {
                    manifest.source_kind.clone()
                },
            )
        } else if self.plugin_binary_path().is_file() {
            let bin = self.plugin_binary_path();
            let verified = !manifest.sha256.is_empty()
                && compute_file_sha256_cached(&bin)
                    .map(|actual| actual.eq_ignore_ascii_case(&manifest.sha256))
                    .unwrap_or(false);
            (
                verified,
                bin.to_string_lossy().into_owned(),
                "plugin".to_string(),
            )
        } else {
            (false, String::new(), "none".to_string())
        };

        // Avoid walking PATH and spawning `--help` subprocesses on every status query once verified.
        let detected = if binary_installed {
            Vec::new()
        } else {
            detect_system_whisper_candidates()
        };

        let mut models = canonical_whisper_models();
        let mut first_installed: Option<(String, String)> = None;
        let mut active_path = String::new();
        for m in &mut models {
            let p = self.models_dir.join(&m.filename);
            if let Ok(meta) = fs::metadata(&p) {
                if meta.is_file() && meta.len() >= 1024 * 1024 {
                    m.installed = true;
                    m.local_path = p.to_string_lossy().into_owned();
                    m.actual_size_bytes = meta.len();
                    if first_installed.is_none() {
                        first_installed = Some((m.id.clone(), m.local_path.clone()));
                    }
                    if m.id == manifest.active_model_id {
                        active_path = m.local_path.clone();
                    }
                }
            }
        }

        let (active_model_id, active_model_path) = if !active_path.is_empty() {
            (manifest.active_model_id.clone(), active_path)
        } else if let Some((id, p)) = first_installed {
            (id, p)
        } else {
            ("base".to_string(), String::new())
        };

        WhisperEngineStatus {
            binary_installed,
            binary_path,
            source_kind,
            active_model_id,
            active_model_path,
            detected_binaries: detected,
            models,
        }
    }

    pub fn enable_binary(&self, binary_path: &Path) -> MediaResult<WhisperEngineStatus> {
        self.enable_binary_with_source(binary_path, "system")
    }

    fn enable_binary_with_source(
        &self,
        binary_path: &Path,
        source_kind: &str,
    ) -> MediaResult<WhisperEngineStatus> {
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
        if !matches!(
            fname.as_str(),
            "whisper-cli"
                | "whisper-cli.exe"
                | "whisper-cpp"
                | "whisper-cpp.exe"
                | "whisper"
                | "whisper.exe"
                | "main"
                | "main.exe"
        ) {
            return Err(MediaError::Plugin(
                "请选择标准的离线语音转录可执行文件".to_string(),
            ));
        }
        if !binary_path.is_file() {
            return Err(MediaError::Plugin(format!(
                "所选离线语音组件文件不存在: {}",
                binary_path.display()
            )));
        }
        let canonical = fs::canonicalize(binary_path).unwrap_or_else(|_| binary_path.to_path_buf());
        if is_unc_network_path(&canonical) {
            return Err(MediaError::Plugin(
                "出于安全考虑，不允许直接执行指向网络共享路径的可执行文件".to_string(),
            ));
        }
        if !probe_whisper_help(&canonical, Duration::from_secs(5)) {
            return Err(MediaError::Plugin(
                "所选文件未能通过离线语音组件校验".to_string(),
            ));
        }
        let sha256 = compute_file_sha256(&canonical)?;
        let mut manifest = self.read_manifest();
        manifest.source_kind = source_kind.to_string();
        manifest.binary_path = canonical.to_string_lossy().into_owned();
        manifest.sha256 = sha256;
        self.write_manifest(&manifest)?;
        Ok(self.get_status())
    }

    /// Automatically binds an already-installed plugin binary or a verified system `whisper-cli`
    /// candidate into `manifest.json` when no valid engine is currently configured.
    pub fn auto_bind_detected_if_missing(&self) -> Option<WhisperEngineStatus> {
        if self.resolve_configured_binary().is_ok() {
            return None;
        }
        let plugin_bin = self.plugin_binary_path();
        if plugin_bin.is_file() {
            if let Ok(status) = self.enable_binary_with_source(&plugin_bin, "plugin") {
                if status.binary_installed {
                    return Some(status);
                }
            }
        }
        for cand in detect_system_whisper_candidates() {
            if let Ok(status) = self.enable_binary_with_source(Path::new(&cand.path), "system") {
                if status.binary_installed {
                    return Some(status);
                }
            }
        }
        None
    }

    /// Extracts `whisper-cli` and all sibling shared libraries (`*.dll` / `*.dylib` / `*.so*`)
    /// from an official prebuilt zip archive into `<app_data>/plugins/whisper/bin/`, verifies
    /// `--help`, records SHA-256 in `manifest.json`, and returns the live ready status.
    pub fn install_runtime_from_zip(
        &self,
        zip_path: &Path,
        expected_zip_sha256: Option<&str>,
    ) -> MediaResult<WhisperEngineStatus> {
        self.install_runtime_from_zip_inner(zip_path, expected_zip_sha256, true)
    }

    fn install_runtime_from_zip_inner(
        &self,
        zip_path: &Path,
        expected_zip_sha256: Option<&str>,
        verify_executable: bool,
    ) -> MediaResult<WhisperEngineStatus> {
        if !zip_path.is_file() {
            return Err(MediaError::Plugin(format!(
                "离线语音引擎压缩包不存在: {}",
                zip_path.display()
            )));
        }
        if let Some(exp) = expected_zip_sha256.map(str::trim).filter(|s| !s.is_empty()) {
            let actual = compute_file_sha256(zip_path)?;
            if !actual.eq_ignore_ascii_case(exp) {
                return Err(MediaError::Plugin(format!(
                    "离线语音引擎压缩包 SHA-256 校验未通过（预期 {exp}，实际 {actual}）"
                )));
            }
        }

        let file = fs::File::open(zip_path)
            .map_err(|e| MediaError::Plugin(format!("打开离线语音引擎压缩包失败: {e}")))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| MediaError::Plugin(format!("解析离线语音引擎压缩包失败: {e}")))?;

        #[cfg(target_os = "windows")]
        let target_exe_name = "whisper-cli.exe";
        #[cfg(not(target_os = "windows"))]
        let target_exe_name = "whisper-cli";

        let mut exe_index: Option<(usize, String)> = None;
        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| MediaError::Plugin(format!("读取压缩包条目失败: {e}")))?;
            if entry.is_dir() {
                continue;
            }
            let Some(enclosed) = entry.enclosed_name() else {
                continue;
            };
            let Some(fname) = enclosed.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if fname.eq_ignore_ascii_case(target_exe_name) {
                let parent = enclosed
                    .parent()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                exe_index = Some((i, parent));
                break;
            }
        }

        let Some((main_idx, main_parent)) = exe_index else {
            return Err(MediaError::Plugin(format!(
                "压缩包中未找到 {target_exe_name} 可执行文件"
            )));
        };

        fs::create_dir_all(&self.plugin_dir)
            .map_err(|e| MediaError::Plugin(format!("创建 Whisper 插件目录失败: {e}")))?;
        let staging_dir = self.plugin_dir.join(format!(
            "bin_staging_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&staging_dir)
            .map_err(|e| MediaError::Plugin(format!("创建临时解压目录失败: {e}")))?;

        let extract_res: MediaResult<PathBuf> = (|| {
            const MAX_ENTRY_BYTES: u64 = 160 * 1024 * 1024;
            const MAX_TOTAL_EXTRACTED_BYTES: u64 = 192 * 1024 * 1024;
            const MAX_EXTRACTED_FILES: usize = 32;
            let mut extracted_exe: Option<PathBuf> = None;
            let mut total_extracted_bytes: u64 = 0;
            let mut extracted_files: usize = 0;

            for i in 0..archive.len() {
                let entry = archive
                    .by_index(i)
                    .map_err(|e| MediaError::Plugin(format!("读取压缩包文件失败: {e}")))?;
                if entry.is_dir() {
                    continue;
                }
                if let Some(mode) = entry.unix_mode() {
                    if (mode & 0o170000) == 0o120000 {
                        // Skip Unix symlink entries to prevent link-based traversal
                        continue;
                    }
                }
                let Some(enclosed) = entry.enclosed_name() else {
                    continue;
                };
                let Some(fname) = enclosed.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let lower = fname.to_ascii_lowercase();
                let parent = enclosed
                    .parent()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();

                let is_main_exe = i == main_idx;
                let is_companion_lib = parent.eq_ignore_ascii_case(&main_parent)
                    && (lower.ends_with(".dll")
                        || lower.ends_with(".dylib")
                        || lower.ends_with(".so")
                        || lower.contains(".so."));

                if !is_main_exe && !is_companion_lib {
                    continue;
                }
                extracted_files += 1;
                if extracted_files > MAX_EXTRACTED_FILES {
                    return Err(MediaError::Plugin(
                        "压缩包包含过多文件，已中止解压".to_string(),
                    ));
                }
                if entry.size() > MAX_ENTRY_BYTES {
                    return Err(MediaError::Plugin(format!(
                        "压缩包文件 {fname} 体积超出安全限制"
                    )));
                }

                let dst_name = if is_main_exe {
                    target_exe_name
                } else {
                    fname
                };
                let dst_path = staging_dir.join(dst_name);
                let mut out_file = fs::File::create(&dst_path).map_err(|e| {
                    MediaError::Plugin(format!("写入引擎文件 {dst_name} 失败: {e}"))
                })?;
                let copied = std::io::copy(&mut entry.take(MAX_ENTRY_BYTES + 1), &mut out_file)
                    .map_err(|e| MediaError::Plugin(format!("解压引擎文件 {dst_name} 失败: {e}")))?;
                if copied == 0 || copied > MAX_ENTRY_BYTES {
                    return Err(MediaError::Plugin(format!(
                        "压缩包文件 {dst_name} 解压体积异常（{copied} 字节），已中止安装"
                    )));
                }
                total_extracted_bytes = total_extracted_bytes.saturating_add(copied);
                if total_extracted_bytes > MAX_TOTAL_EXTRACTED_BYTES {
                    return Err(MediaError::Plugin(
                        "压缩包累计解压体积超出安全上限，已中止安装".to_string(),
                    ));
                }
                #[cfg(unix)]
                if is_main_exe {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&dst_path, fs::Permissions::from_mode(0o755));
                }
                if is_main_exe {
                    extracted_exe = Some(dst_path);
                }
            }

            let exe_path = extracted_exe.ok_or_else(|| {
                MediaError::Plugin(format!("未能解压 {target_exe_name} 可执行文件"))
            })?;
            if verify_executable && !probe_whisper_help(&exe_path, Duration::from_secs(6)) {
                return Err(MediaError::Plugin(
                    "自动下载的离线语音引擎自检未通过（--help 验证失败）".to_string(),
                ));
            }
            Ok(exe_path)
        })();

        if let Err(err) = extract_res {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(err);
        }

        let final_bin_dir = self.plugin_bin_dir();
        let backup_bin_dir = self.plugin_dir.join("bin_old");
        let _ = fs::remove_dir_all(&backup_bin_dir);
        if final_bin_dir.exists() {
            fs::rename(&final_bin_dir, &backup_bin_dir).map_err(|e| {
                let _ = fs::remove_dir_all(&staging_dir);
                MediaError::Plugin(format!("替换旧版离线语音引擎目录失败: {e}"))
            })?;
        }
        if let Err(e) = fs::rename(&staging_dir, &final_bin_dir) {
            if backup_bin_dir.exists() {
                let _ = fs::rename(&backup_bin_dir, &final_bin_dir);
            }
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(MediaError::Plugin(format!("激活离线语音引擎目录失败: {e}")));
        }
        let _ = fs::remove_dir_all(&backup_bin_dir);

        let installed_exe = final_bin_dir.join(target_exe_name);
        let canonical =
            fs::canonicalize(&installed_exe).unwrap_or_else(|_| installed_exe.clone());
        let sha256 = compute_file_sha256(&canonical)?;
        let mut manifest = self.read_manifest();
        manifest.source_kind = "plugin".to_string();
        manifest.binary_path = canonical.to_string_lossy().into_owned();
        manifest.sha256 = sha256;
        self.write_manifest(&manifest)?;
        Ok(self.get_status())
    }

    pub fn set_active_model(&self, model_id: &str) -> MediaResult<WhisperEngineStatus> {
        let valid = canonical_whisper_models().iter().any(|m| m.id == model_id);
        if !valid {
            return Err(MediaError::Plugin(format!("未知的 Whisper 模型规格: {model_id}")));
        }
        let mut manifest = self.read_manifest();
        manifest.active_model_id = model_id.to_string();
        self.write_manifest(&manifest)?;
        Ok(self.get_status())
    }

    pub fn delete_model(&self, model_id: &str) -> MediaResult<WhisperEngineStatus> {
        if let Some(p) = self.model_file_path(model_id) {
            if p.is_file() {
                fs::remove_file(&p)
                    .map_err(|e| MediaError::Plugin(format!("删除 Whisper 模型失败: {e}")))?;
            }
        }
        Ok(self.get_status())
    }

    /// Fast binary/model lookup without scanning PATH or spawning `--help` subprocesses.
    /// Verifies pinned `manifest.sha256` whenever a manifest digest is recorded.
    pub fn resolve_configured_binary(&self) -> MediaResult<(PathBuf, Option<PathBuf>)> {
        let manifest = self.read_manifest();
        let binary_path = if !manifest.binary_path.is_empty() && Path::new(&manifest.binary_path).is_file() {
            let bin = PathBuf::from(&manifest.binary_path);
            if manifest.sha256.is_empty() {
                return Err(MediaError::Plugin(
                    "本地 Whisper 可执行文件缺少 SHA-256 校验记录，请重新校验绑定".to_string(),
                ));
            }
            let actual = compute_file_sha256_cached(&bin)?;
            if !actual.eq_ignore_ascii_case(&manifest.sha256) {
                return Err(MediaError::Plugin(
                    "离线语音组件校验与已登记记录不一致，请重新启用".to_string(),
                ));
            }
            Some(bin)
        } else if self.plugin_binary_path().is_file() && !manifest.sha256.is_empty() {
            let bin = self.plugin_binary_path();
            let actual = compute_file_sha256_cached(&bin)?;
            if !actual.eq_ignore_ascii_case(&manifest.sha256) {
                return Err(MediaError::Plugin(
                    "离线语音组件校验未通过，请重新安装或启用".to_string(),
                ));
            }
            Some(bin)
        } else {
            None
        }
        .ok_or_else(|| {
            MediaError::Plugin(
                "尚未检测到本地 Whisper 引擎（whisper-cli），请在「影音 → AI 字幕扩展中心」指定或安装 whisper-cli".to_string(),
            )
        })?;

        let active_model = self
            .model_file_path(&manifest.active_model_id)
            .filter(|p| p.is_file())
            .or_else(|| {
                canonical_whisper_models()
                    .into_iter()
                    .map(|m| self.models_dir.join(m.filename))
                    .find(|p| fs::metadata(p).map(|m| m.is_file() && m.len() >= 1024 * 1024).unwrap_or(false))
            });

        Ok((binary_path, active_model))
    }

    /// Extracts a 16kHz Mono PCM WAV audio window from any local or remote media input via FFmpeg.
    pub fn extract_pcm16k_wav_chunk(
        ffmpeg_bin: &Path,
        source_input: &str,
        start_sec: f64,
        duration_sec: f64,
        wav_output: &Path,
        extra_headers: Option<&str>,
    ) -> MediaResult<bool> {
        Self::extract_pcm16k_wav_chunk_cancelable(
            ffmpeg_bin,
            source_input,
            start_sec,
            duration_sec,
            wav_output,
            extra_headers,
            None,
        )
    }

    pub fn extract_pcm16k_wav_chunk_cancelable(
        ffmpeg_bin: &Path,
        source_input: &str,
        start_sec: f64,
        duration_sec: f64,
        wav_output: &Path,
        extra_headers: Option<&str>,
        cancel_flag: Option<&std::sync::atomic::AtomicBool>,
    ) -> MediaResult<bool> {
        Self::extract_pcm16k_wav_chunk_ex(
            ffmpeg_bin,
            source_input,
            start_sec,
            duration_sec,
            wav_output,
            extra_headers,
            false,
            cancel_flag,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn extract_pcm16k_wav_chunk_ex(
        ffmpeg_bin: &Path,
        source_input: &str,
        start_sec: f64,
        duration_sec: f64,
        wav_output: &Path,
        extra_headers: Option<&str>,
        vocal_clarity_filter: bool,
        cancel_flag: Option<&std::sync::atomic::AtomicBool>,
    ) -> MediaResult<bool> {
        let lower_in = source_input.trim().to_ascii_lowercase();
        let proto_wl = if lower_in.starts_with("http://") || lower_in.starts_with("https://") {
            "http,https,tcp,tls"
        } else {
            "file,pipe"
        };
        let mut cmd = Command::new(ffmpeg_bin);
        configure_hidden_command(&mut cmd);
        cmd.args(["-y", "-loglevel", "error", "-protocol_whitelist", proto_wl]);
        if let Some(hdrs) = extra_headers
            .map(str::trim)
            .filter(|h| !h.is_empty() && !h.contains('\0') && !h.trim_end_matches(['\r', '\n']).contains(['\r', '\n']))
        {
            cmd.arg("-headers").arg(hdrs);
        }
        cmd.args([
            "-ss",
            &format!("{:.3}", start_sec.max(0.0)),
            "-t",
            &format!("{:.3}", duration_sec.clamp(2.0, 360.0)),
            "-i",
            source_input,
            "-vn",
        ]);
        if vocal_clarity_filter {
            // Attenuates sub-bass kick drums & high cymbal hiss while normalizing sung vocals so
            // Whisper keeps vocal clarity even over loud accompaniment.
            cmd.args(["-af", "highpass=f=110,lowpass=f=7600,dynaudnorm=f=150:g=11:m=6"]);
        }
        cmd.args([
            "-ac",
            "1",
            "-ar",
            "16000",
            "-c:a",
            "pcm_s16le",
        ]);
        cmd.arg(wav_output);
        let (ok, stderr) = run_cancelable_command(
            &mut cmd,
            cancel_flag,
            Duration::from_secs(90),
            "调用 FFmpeg 抽取音频分片失败",
        )?;
        if !ok {
            return Err(MediaError::Plugin(format!(
                "音频分片抽取失败: {}",
                stderr.lines().next_back().unwrap_or("unknown")
            )));
        }
        let size = fs::metadata(wav_output).map(|m| m.len()).unwrap_or(0);
        // WAV header is 44 bytes; > 1600 bytes means > 0.05s of real PCM audio
        Ok(size > 1600)
    }

    /// Extracts a stereo 16kHz PCM16 WAV window and runs the Mid/Side center-vocal isolation
    /// pre-filter (`isolate_vocals_pcm16_wav_file`) into `wav_output` so heavy-BGM songs yield
    /// crisp lyrics when passed into offline speech recognition.
    #[allow(clippy::too_many_arguments)]
    pub fn extract_pcm16k_wav_chunk_vocal_isolated(
        ffmpeg_bin: &Path,
        source_input: &str,
        start_sec: f64,
        duration_sec: f64,
        wav_output: &Path,
        extra_headers: Option<&str>,
        enable_vocal_isolation: bool,
        cancel_flag: Option<&std::sync::atomic::AtomicBool>,
    ) -> MediaResult<bool> {
        if !enable_vocal_isolation {
            return Self::extract_pcm16k_wav_chunk_ex(
                ffmpeg_bin,
                source_input,
                start_sec,
                duration_sec,
                wav_output,
                extra_headers,
                true,
                cancel_flag,
            );
        }

        let lower_in = source_input.trim().to_ascii_lowercase();
        let proto_wl = if lower_in.starts_with("http://") || lower_in.starts_with("https://") {
            "http,https,tcp,tls"
        } else {
            "file,pipe"
        };
        let raw_stereo_wav = wav_output.with_extension("stereo_raw.wav");
        let _cleanup = TempFileCleanup(vec![raw_stereo_wav.clone()]);

        let mut cmd = Command::new(ffmpeg_bin);
        configure_hidden_command(&mut cmd);
        cmd.args(["-y", "-loglevel", "error", "-protocol_whitelist", proto_wl]);
        if let Some(hdrs) = extra_headers.map(str::trim).filter(|h| {
            !h.is_empty()
                && !h.contains('\0')
                && !h.trim_end_matches(['\r', '\n']).contains(['\r', '\n'])
        }) {
            cmd.arg("-headers").arg(hdrs);
        }
        cmd.args([
            "-ss",
            &format!("{:.3}", start_sec.max(0.0)),
            "-t",
            &format!("{:.3}", duration_sec.clamp(2.0, 360.0)),
            "-i",
            source_input,
            "-vn",
            "-ac",
            "2",
            "-ar",
            "16000",
            "-c:a",
            "pcm_s16le",
        ]);
        cmd.arg(&raw_stereo_wav);

        let (ok, stderr) = run_cancelable_command(
            &mut cmd,
            cancel_flag,
            Duration::from_secs(90),
            "抽取立体声人声提纯音频分片失败",
        )?;
        if !ok {
            return Err(MediaError::Plugin(format!(
                "立体声音频分片抽取失败: {}",
                stderr.lines().next_back().unwrap_or("unknown")
            )));
        }
        let size = fs::metadata(&raw_stereo_wav).map(|m| m.len()).unwrap_or(0);
        if size <= 1600 {
            return Ok(false);
        }
        crate::karaoke_pgs_tags::isolate_vocals_pcm16_wav_file(&raw_stereo_wav, wav_output)
            .map_err(MediaError::Plugin)?;
        let out_size = fs::metadata(wav_output).map(|m| m.len()).unwrap_or(0);
        Ok(out_size > 1600)
    }

    /// Runs streaming transcription with optional PCM16 vocal isolation pre-filter applied directly
    /// to an input WAV file before passing it to the speech recognizer.
    #[allow(clippy::too_many_arguments)]
    pub fn transcribe_wav_streaming_with_vocal_isolation<F>(
        &self,
        wav_path: &Path,
        language: &str,
        model_id_override: Option<&str>,
        opts: &WhisperTranscribeOptions,
        enable_vocal_isolation: bool,
        cancel_flag: Option<&std::sync::atomic::AtomicBool>,
        on_segment: F,
    ) -> MediaResult<usize>
    where
        F: FnMut(BilingualSubtitleCue),
    {
        if !enable_vocal_isolation {
            return self.transcribe_wav_streaming_cancelable(
                wav_path,
                language,
                model_id_override,
                opts,
                cancel_flag,
                on_segment,
            );
        }
        let iso_wav = wav_path.with_extension("vocal_iso.wav");
        let _cleanup = TempFileCleanup(vec![iso_wav.clone()]);
        crate::karaoke_pgs_tags::isolate_vocals_pcm16_wav_file(wav_path, &iso_wav)
            .map_err(MediaError::Plugin)?;
        self.transcribe_wav_streaming_cancelable(
            &iso_wav,
            language,
            model_id_override,
            opts,
            cancel_flag,
            on_segment,
        )
    }

    /// Runs local Whisper transcription on a 16kHz WAV file and parses timestamped cues.
    pub fn transcribe_wav_chunk(
        &self,
        wav_path: &Path,
        language: &str,
        model_id_override: Option<&str>,
    ) -> MediaResult<Vec<BilingualSubtitleCue>> {
        self.transcribe_wav_chunk_cancelable(wav_path, language, model_id_override, None)
    }

    pub fn transcribe_wav_chunk_cancelable(
        &self,
        wav_path: &Path,
        language: &str,
        model_id_override: Option<&str>,
        cancel_flag: Option<&std::sync::atomic::AtomicBool>,
    ) -> MediaResult<Vec<BilingualSubtitleCue>> {
        let mut collected = Vec::new();
        self.transcribe_wav_streaming_cancelable(
            wav_path,
            language,
            model_id_override,
            &WhisperTranscribeOptions::default(),
            cancel_flag,
            |cue| collected.push(cue),
        )?;
        Ok(collected)
    }

    /// Runs a single high-speed `whisper-cli` process (Flash Attention, greedy decoding, optimal CPU
    /// threads, and optional music vocal settings) and streams each decoded `[t0 --> t1] text` line
    /// to `on_segment` immediately as `whisper-cli` flushes `stdout` (zero model reload across chunks).
    pub fn transcribe_wav_streaming_cancelable<F>(
        &self,
        wav_path: &Path,
        language: &str,
        model_id_override: Option<&str>,
        opts: &WhisperTranscribeOptions,
        cancel_flag: Option<&std::sync::atomic::AtomicBool>,
        mut on_segment: F,
    ) -> MediaResult<usize>
    where
        F: FnMut(BilingualSubtitleCue),
    {
        use std::io::BufRead as _;
        use std::sync::atomic::Ordering;

        let (binary_path, default_model) = self.resolve_configured_binary()?;
        let model_path = model_id_override
            .and_then(|id| self.model_file_path(id))
            .filter(|p| p.is_file())
            .or(default_model)
            .ok_or_else(|| {
                MediaError::Plugin(
                    "尚未下载离线语音包，请先在「扩展插件」任选一个体积下载".to_string(),
                )
            })?;

        let out_base = wav_path.with_extension("wh_out");
        let json_out = PathBuf::from(format!("{}.json", out_base.display()));
        let srt_out = PathBuf::from(format!("{}.srt", out_base.display()));
        let _cleanup = TempFileCleanup(vec![json_out.clone(), srt_out.clone()]);
        let lang = sanitize_whisper_language(language);
        let threads = opts.threads.clamp(1, 16);

        let mut cmd = Command::new(&binary_path);
        configure_hidden_command(&mut cmd);
        cmd.arg("-m")
            .arg(&model_path)
            .arg("-f")
            .arg(wav_path)
            .arg("-l")
            .arg(&lang)
            .arg("-t")
            .arg(threads.to_string())
            .arg("-bs")
            .arg("1")
            .arg("-bo")
            .arg("1")
            .arg("-fa")
            .arg("-oj")
            .arg("-of")
            .arg(&out_base)
            .arg("-np");

        if opts.max_line_chars >= 20 {
            cmd.arg("-ml").arg(opts.max_line_chars.to_string());
        }
        if let Some(ac) = opts.audio_ctx_override {
            cmd.arg("-ac").arg(ac.clamp(256, 1500).to_string());
        }
        if let Some(ref prompt) = opts.initial_prompt {
            let trimmed = prompt.trim();
            if !trimmed.is_empty() {
                cmd.arg("--prompt").arg(trimmed);
            }
        }
        if opts.is_music {
            // Music accompaniment inflates Whisper's default no-speech probability (0.60) and
            // repetitive choruses trigger text-context hallucination loops unless `-mc 0` is set.
            cmd.args(["-nth", "0.85", "-mc", "0"]);
        }

        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| MediaError::Plugin(format!("启动离线语音转录引擎失败: {e}")))?;

        let (tx, rx) = std::sync::mpsc::channel::<BilingualSubtitleCue>();
        let out_reader = child.stdout.take().map(|out| {
            std::thread::spawn(move || {
                let mut reader = std::io::BufReader::new(out);
                let mut line = String::new();
                while let Ok(n) = reader.read_line(&mut line) {
                    if n == 0 {
                        break;
                    }
                    if let Some(cue) = parse_whisper_stdout_segment_line(&line) {
                        if tx.send(cue).is_err() {
                            break;
                        }
                    }
                    line.clear();
                }
            })
        });
        let err_reader = child.stderr.take().map(|err| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = err.take(64 * 1024).read_to_end(&mut buf);
                String::from_utf8_lossy(&buf).into_owned()
            })
        });

        let deadline = Instant::now() + Duration::from_secs(600);
        let mut streamed_count = 0usize;
        let mut stdout_closed = out_reader.is_none();

        let exit_status = loop {
            if cancel_flag.is_some_and(|f| f.load(Ordering::SeqCst)) {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = out_reader {
                    let _ = h.join();
                }
                if let Some(h) = err_reader {
                    let _ = h.join();
                }
                return Err(MediaError::Plugin("任务已取消".to_string()));
            }
            if !stdout_closed {
                match rx.recv_timeout(Duration::from_millis(35)) {
                    Ok(cue) => {
                        streamed_count += 1;
                        on_segment(cue);
                        while let Ok(more) = rx.try_recv() {
                            streamed_count += 1;
                            on_segment(more);
                        }
                        continue;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        stdout_closed = true;
                    }
                }
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        if let Some(h) = out_reader {
                            let _ = h.join();
                        }
                        if let Some(h) = err_reader {
                            let _ = h.join();
                        }
                        return Err(MediaError::Plugin("离线语音转录执行超时".to_string()));
                    }
                    if stdout_closed {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(h) = out_reader {
                        let _ = h.join();
                    }
                    if let Some(h) = err_reader {
                        let _ = h.join();
                    }
                    return Err(MediaError::Plugin(format!("等待离线语音转录进程失败: {e}")));
                }
            }
        };

        if let Some(h) = out_reader {
            let _ = h.join();
        }
        while let Ok(cue) = rx.try_recv() {
            streamed_count += 1;
            on_segment(cue);
        }
        let stderr = err_reader.and_then(|h| h.join().ok()).unwrap_or_default();

        // Fallback to JSON/SRT file output if a custom user-supplied binary suppressed stdout lines
        if streamed_count == 0 {
            if json_out.is_file() {
                let txt = fs::read_to_string(&json_out)
                    .map_err(|e| MediaError::Plugin(format!("读取离线语音识别结果失败: {e}")))?;
                let fallback = parse_whisper_json_output(&txt).map_err(MediaError::Plugin)?;
                for cue in fallback {
                    streamed_count += 1;
                    on_segment(cue);
                }
            } else if srt_out.is_file() {
                let txt = fs::read_to_string(&srt_out)
                    .map_err(|e| MediaError::Plugin(format!("读取离线语音字幕结果失败: {e}")))?;
                for cue in parse_subtitle_text(&txt, "srt").cues {
                    streamed_count += 1;
                    on_segment(cue);
                }
            } else if !exit_status.success() {
                return Err(MediaError::Plugin(format!(
                    "离线语音转录失败: {}",
                    stderr.lines().next_back().unwrap_or("unknown")
                )));
            }
        }

        Ok(streamed_count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whisper_model_catalog_and_json_parser_work() {
        let models = canonical_whisper_models();
        assert!(models.len() >= 5);
        assert!(models.iter().any(|m| m.id == "base" && m.mirror_url.contains("hf-mirror.com")));

        let sample = r#"{
          "transcription": [
            {"offsets": {"from": 420, "to": 3180}, "text": " Hello everyone, welcome back."},
            {"offsets": {"from": 3200, "to": 3500}, "text": "[BLANK_AUDIO]"},
            {"offsets": {"from": 3600, "to": 6900}, "text": " Today we build an offline subtitle engine."}
          ]
        }"#;
        let cues = parse_whisper_json_output(sample).expect("parse json");
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].start_ms, 420);
        assert_eq!(cues[0].primary_text, "Hello everyone, welcome back.");
        assert_eq!(cues[1].start_ms, 3600);

        let live = parse_whisper_stdout_segment_line("[00:01:12.450 --> 00:01:16.800]   Catch my breath")
            .expect("parse live stdout line");
        assert_eq!(live.start_ms, 72_450);
        assert_eq!(live.end_ms, 76_800);
        assert_eq!(live.primary_text, "Catch my breath");
        assert!(parse_whisper_stdout_segment_line("[00:00:00.000 --> 00:00:02.000]  [MUSIC]").is_none());
        assert!(parse_whisper_stdout_segment_line("[00:00:00.000 --> 00:00:02.000]  ♪ ♪").is_none());
        assert_eq!(compute_whisper_audio_ctx(10.0), Some(576));
        assert_eq!(compute_whisper_audio_ctx(30.0), None);
        assert!(optimal_whisper_threads() >= 2);
    }

    #[test]
    fn whisper_runtime_zip_install_extracts_binary_and_companion_libs() {
        use std::io::Write as _;
        let tmp_root = std::env::temp_dir().join(format!(
            "pinshot_whisper_zip_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp_root).expect("create temp root");

        let zip_path = tmp_root.join("whisper-bin.zip");
        {
            let f = fs::File::create(&zip_path).expect("create zip");
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            #[cfg(target_os = "windows")]
            let exe_entry = "Release/whisper-cli.exe";
            #[cfg(not(target_os = "windows"))]
            let exe_entry = "Release/whisper-cli";

            zw.start_file(exe_entry, opts).expect("start exe");
            zw.write_all(b"fake-whisper-cli-binary-payload").expect("write exe");
            zw.start_file("Release/whisper.dll", opts).expect("start dll 1");
            zw.write_all(b"fake-whisper-dll").expect("write dll 1");
            zw.start_file("Release/ggml-base.dll", opts).expect("start dll 2");
            zw.write_all(b"fake-ggml-base-dll").expect("write dll 2");
            zw.start_file("Release/README.txt", opts).expect("start txt");
            zw.write_all(b"should-not-extract").expect("write txt");
            zw.finish().expect("finish zip");
        }

        let sha = compute_file_sha256(&zip_path).expect("zip sha256");
        let mgr = WhisperPluginManager::new(&tmp_root);

        // Wrong SHA-256 must be rejected
        assert!(mgr
            .install_runtime_from_zip_inner(&zip_path, Some("0000000000000000000000000000000000000000000000000000000000000000"), false)
            .is_err());

        // Valid SHA-256 installs binary + companion DLLs and updates manifest
        let status = mgr
            .install_runtime_from_zip_inner(&zip_path, Some(&sha), false)
            .expect("install runtime zip");
        assert!(status.binary_installed);
        assert_eq!(status.source_kind, "plugin");
        assert!(mgr.plugin_bin_dir().join("whisper.dll").is_file());
        assert!(mgr.plugin_bin_dir().join("ggml-base.dll").is_file());
        assert!(!mgr.plugin_bin_dir().join("README.txt").exists());
        assert!(mgr.resolve_configured_binary().is_ok());

        let _ = fs::remove_dir_all(&tmp_root);
    }
}
