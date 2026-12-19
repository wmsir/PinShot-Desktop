//! Local offline `whisper.cpp` binary & GGML model manager + chunked real-time transcription runner.
//! Strictly follows PinShot's lightweight installer architecture: zero models bundled in installer;
//! users detect system `whisper-cli` or install on-demand into `<app_data>/plugins/whisper/`.

use crate::ffmpeg_plugin::compute_file_sha256;
use crate::native_engine::{MediaError, MediaResult};
use pinshot_core::{parse_subtitle_text, BilingualSubtitleCue};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
            label: "Whisper Tiny（极速 · ~75 MB）".into(),
            filename: "ggml-tiny.bin".into(),
            size_mb: 75,
            recommended_for: "低配笔记本实时预览 / 英文清晰网课".into(),
            download_url: format!("{HF_BASE}/ggml-tiny.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-tiny.bin"),
            ..Default::default()
        },
        WhisperModelSpec {
            id: "base".into(),
            label: "Whisper Base（均衡 · ~142 MB · 推荐）".into(),
            filename: "ggml-base.bin".into(),
            size_mb: 142,
            recommended_for: "日常生肉视频、TED、播客实时双语字幕".into(),
            download_url: format!("{HF_BASE}/ggml-base.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-base.bin"),
            ..Default::default()
        },
        WhisperModelSpec {
            id: "small".into(),
            label: "Whisper Small（高精度 · ~466 MB）".into(),
            filename: "ggml-small.bin".into(),
            size_mb: 466,
            recommended_for: "中英混合 / 日语动漫 / 专业术语网课".into(),
            download_url: format!("{HF_BASE}/ggml-small.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-small.bin"),
            ..Default::default()
        },
        WhisperModelSpec {
            id: "large-v3-turbo-q5_0".into(),
            label: "Whisper Large-v3-Turbo Q5（旗舰极速 · ~547 MB）".into(),
            filename: "ggml-large-v3-turbo-q5_0.bin".into(),
            size_mb: 547,
            recommended_for: "复杂口音 / 电影对白 / 接近旗舰精度且速度极快".into(),
            download_url: format!("{HF_BASE}/ggml-large-v3-turbo-q5_0.bin"),
            mirror_url: format!("{MIRROR_BASE}/ggml-large-v3-turbo-q5_0.bin"),
            ..Default::default()
        },
        WhisperModelSpec {
            id: "medium".into(),
            label: "Whisper Medium（专业精听 · ~1.5 GB）".into(),
            filename: "ggml-medium.bin".into(),
            size_mb: 1530,
            recommended_for: "电影长片离线精听与高准确率转录".into(),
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

/// Parses `whisper-cli -oj` JSON transcription payloads into normalized subtitle cues.
pub fn parse_whisper_json_output(raw_json: &str) -> Result<Vec<BilingualSubtitleCue>, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析 Whisper JSON 输出失败: {e}"))?;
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
        if text.is_empty() || text == "[BLANK_AUDIO]" || text == "(blank audio)" {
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

    pub fn plugin_binary_path(&self) -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            self.plugin_dir.join("whisper-cli.exe")
        }
        #[cfg(not(target_os = "windows"))]
        {
            self.plugin_dir.join("whisper-cli")
        }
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
            .map_err(|e| MediaError::Plugin(format!("创建 Whisper 插件目录失败: {e}")))?;
        let json = serde_json::to_string_pretty(manifest)
            .map_err(|e| MediaError::Plugin(e.to_string()))?;
        fs::write(self.manifest_path(), json)
            .map_err(|e| MediaError::Plugin(format!("保存 Whisper 清单失败: {e}")))?;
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
        let detected = detect_system_whisper_candidates();

        // Keep `binary_installed` strictly aligned with `resolve_configured_binary()` so the UI
        // never displays "Ready" for an unpinned PATH candidate or a modified/stale SHA-256 hash.
        let (binary_installed, binary_path, source_kind) = if !manifest.binary_path.is_empty()
            && Path::new(&manifest.binary_path).is_file()
        {
            let bin = Path::new(&manifest.binary_path);
            let verified = !manifest.sha256.is_empty()
                && compute_file_sha256(bin)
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
                && compute_file_sha256(&bin)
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
        let raw_str = binary_path.to_string_lossy();
        if raw_str.starts_with("\\\\") || raw_str.starts_with("//") {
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
                "指定的 Whisper 可执行文件不存在: {}",
                binary_path.display()
            )));
        }
        let canonical = fs::canonicalize(binary_path).unwrap_or_else(|_| binary_path.to_path_buf());
        if !probe_whisper_help(&canonical, Duration::from_secs(3)) {
            return Err(MediaError::Plugin(
                "未能验证有效的 whisper-cli 可执行文件（--help 执行失败）".to_string(),
            ));
        }
        let sha256 = compute_file_sha256(&canonical)?;
        let mut manifest = self.read_manifest();
        manifest.source_kind = "system".to_string();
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
            let actual = compute_file_sha256(&bin)?;
            if !actual.eq_ignore_ascii_case(&manifest.sha256) {
                return Err(MediaError::Plugin(
                    "本地 Whisper 可执行文件 SHA-256 校验与已登记记录不一致，请重新校验绑定".to_string(),
                ));
            }
            Some(bin)
        } else if self.plugin_binary_path().is_file() && !manifest.sha256.is_empty() {
            let bin = self.plugin_binary_path();
            let actual = compute_file_sha256(&bin)?;
            if !actual.eq_ignore_ascii_case(&manifest.sha256) {
                return Err(MediaError::Plugin(
                    "插件版 Whisper 可执行文件 SHA-256 校验失败，请重新绑定".to_string(),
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
            &format!("{:.3}", duration_sec.clamp(2.0, 120.0)),
            "-i",
            source_input,
            "-vn",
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
        let (binary_path, default_model) = self.resolve_configured_binary()?;
        let model_path = model_id_override
            .and_then(|id| self.model_file_path(id))
            .filter(|p| p.is_file())
            .or(default_model)
            .ok_or_else(|| {
                MediaError::Plugin(
                    "尚未下载 Whisper 离线语音模型，请先在「AI 字幕扩展中心」一键下载 Tiny / Base / Small 模型".to_string(),
                )
            })?;

        let out_base = wav_path.with_extension("wh_out");
        let json_out = PathBuf::from(format!("{}.json", out_base.display()));
        let srt_out = PathBuf::from(format!("{}.srt", out_base.display()));
        let _cleanup = TempFileCleanup(vec![json_out.clone(), srt_out.clone()]);
        let lang = sanitize_whisper_language(language);

        let mut cmd = Command::new(&binary_path);
        configure_hidden_command(&mut cmd);
        cmd.arg("-m")
            .arg(&model_path)
            .arg("-f")
            .arg(wav_path)
            .arg("-l")
            .arg(&lang)
            .arg("-oj")
            .arg("-osrt")
            .arg("-of")
            .arg(&out_base)
            .arg("--no-prints");

        let (ok, stderr) = run_cancelable_command(
            &mut cmd,
            cancel_flag,
            Duration::from_secs(180),
            "启动离线语音转录引擎失败",
        )?;

        let cues = if json_out.is_file() {
            let txt = fs::read_to_string(&json_out)
                .map_err(|e| MediaError::Plugin(format!("读取 Whisper JSON 失败: {e}")))?;
            parse_whisper_json_output(&txt).map_err(MediaError::Plugin)?
        } else if srt_out.is_file() {
            let txt = fs::read_to_string(&srt_out)
                .map_err(|e| MediaError::Plugin(format!("读取 Whisper SRT 失败: {e}")))?;
            parse_subtitle_text(&txt, "srt").cues
        } else if !ok {
            return Err(MediaError::Plugin(format!(
                "Whisper 离线转录失败: {}",
                stderr.lines().next_back().unwrap_or("unknown")
            )));
        } else {
            Vec::new()
        };

        Ok(cues)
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
    }
}
