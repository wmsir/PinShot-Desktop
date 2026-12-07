use crate::native_engine::{MediaError, MediaResult};
use pinshot_core::types::{FfmpegPluginStatus, VideoTranscodeProfile};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FfmpegPluginManifest {
    sha256: String,
    version: String,
    verified: bool,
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

    fn manifest_path(&self) -> PathBuf {
        self.plugin_dir.join("manifest.json")
    }

    pub fn get_status(&self) -> FfmpegPluginStatus {
        let bin = self.binary_path();
        if !bin.is_file() {
            return FfmpegPluginStatus {
                installed: false,
                binary_path: String::new(),
                version: String::new(),
                sha256: String::new(),
                verified: false,
                capabilities: Vec::new(),
            };
        }

        let actual_hash = compute_file_sha256(&bin).unwrap_or_default();
        let manifest: Option<FfmpegPluginManifest> = fs::read_to_string(self.manifest_path())
            .ok()
            .and_then(|txt| serde_json::from_str(&txt).ok());

        let verified = manifest
            .as_ref()
            .map(|m| m.verified && !m.sha256.is_empty() && m.sha256.eq_ignore_ascii_case(&actual_hash))
            .unwrap_or(false);

        let version = probe_ffmpeg_version(&bin)
            .or_else(|| manifest.map(|m| m.version))
            .unwrap_or_else(|| "unknown".to_string());

        FfmpegPluginStatus {
            installed: true,
            binary_path: bin.to_string_lossy().into_owned(),
            version,
            sha256: actual_hash,
            verified,
            capabilities: if verified {
                vec![
                    "webm_vp9".to_string(),
                    "mov_export".to_string(),
                    "mp3_audio_extract".to_string(),
                    "video_trim_speed".to_string(),
                    "hq_palettegen_gif".to_string(),
                ]
            } else {
                Vec::new()
            },
        }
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

        let version = probe_ffmpeg_version(&target).unwrap_or_else(|| "verified-custom".to_string());
        let manifest = FfmpegPluginManifest {
            sha256: actual_sha256,
            version,
            verified: true,
        };
        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| MediaError::Plugin(e.to_string()))?;
        fs::write(self.manifest_path(), json)
            .map_err(|e| MediaError::Plugin(format!("write manifest failed: {e}")))?;

        Ok(self.get_status())
    }

    pub fn uninstall(&self) -> MediaResult<()> {
        if self.plugin_dir.exists() {
            fs::remove_dir_all(&self.plugin_dir)
                .map_err(|e| MediaError::Plugin(format!("uninstall plugin failed: {e}")))?;
        }
        Ok(())
    }

    fn require_verified_binary(&self) -> MediaResult<PathBuf> {
        let status = self.get_status();
        if !status.installed || !status.verified {
            return Err(MediaError::Plugin(
                "尚未安装或校验可选 FFmpeg 插件，请在「设置 -> 可选 FFmpeg 扩展」中完成安装".to_string(),
            ));
        }
        Ok(PathBuf::from(status.binary_path))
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
        cmd.arg("-y").arg("-i").arg(input_path);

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

        cmd.arg(output_path);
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
    ) -> MediaResult<PathBuf> {
        let bin = self.require_verified_binary()?;
        let safe_start = start_sec.max(0.0);
        let safe_speed = speed_factor.clamp(0.25, 4.0);
        let pts_expr = format!("setpts={:.4}*PTS", 1.0 / safe_speed);

        let mut cmd = Command::new(&bin);
        configure_hidden_command(&mut cmd);
        cmd.arg("-y")
            .arg("-ss")
            .arg(format!("{safe_start:.3}"))
            .arg("-i")
            .arg(input_path);
        if let Some(end) = end_sec {
            if end > safe_start {
                cmd.arg("-t").arg(format!("{:.3}", end - safe_start));
            }
        }
        cmd.args(["-vf", &pts_expr, "-an", "-c:v", "libx264", "-movflags", "+faststart"])
            .arg(output_path);

        let output = cmd
            .output()
            .map_err(|e| MediaError::Plugin(format!("failed to launch ffmpeg trim: {e}")))?;
        if !output.status.success() {
            return Err(MediaError::Plugin("ffmpeg trim/speed failed".to_string()));
        }
        Ok(output_path.to_path_buf())
    }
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

fn probe_ffmpeg_version(bin: &Path) -> Option<String> {
    let mut cmd = Command::new(bin);
    configure_hidden_command(&mut cmd);
    let out = cmd.arg("-version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout.lines().next().map(|s| s.trim().to_string())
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
        assert_eq!(st.sha256, real_hash);
        assert!(st.capabilities.iter().any(|c| c == "webm_vp9"));

        // Tampering with installed binary invalidates verification immediately
        fs::write(mgr.binary_path(), b"TAMPERED_BYTES").expect("tamper");
        let tampered = mgr.get_status();
        assert!(tampered.installed);
        assert!(!tampered.verified);

        mgr.uninstall().expect("uninstall");
        assert!(!mgr.get_status().installed);
        let _ = fs::remove_dir_all(&base);
    }
}
