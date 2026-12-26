//! Offline vocal isolation PCM16 DSP pre-filter, audio tag & embedded lyrics reader/writer
//! (MP3 ID3v2.3/v2.4, FLAC VorbisComment/Picture, M4A/MP4 ilst), companion `.lrc`/`.srt`
//! lyrics auto-matcher, and Blu-ray PGS (`.sup`) / DVD VobSub (`.idx`/`.sub`) bitmap subtitle decoder.

use pinshot_core::{parse_subtitle_text, BilingualSubtitleCue};
use pinshot_platform::{encode_rgba_png_fast, RgbaFrame};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_AUDIO_TAG_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_COVER_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_COMPANION_LYRICS_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PGS_DIM: usize = 4096;
const MAX_BITMAP_SUBTITLE_CUES: usize = 10_000;

// ============================================================================
// Minimal Base64 codec (std-only, zero extra crate dependencies)
// ============================================================================

const BASE64_TABLE: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode_base64_std(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(BASE64_TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(BASE64_TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(BASE64_TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn decode_base64_std(input: &str) -> Result<Vec<u8>, String> {
    let stripped = input
        .trim()
        .split_once(";base64,")
        .map_or(input.trim(), |(_, rhs)| rhs);
    let mut vals: Vec<u8> = Vec::with_capacity(stripped.len());
    for b in stripped.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            vals.push(64);
            continue;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("无效的 Base64 数据".to_string()),
        };
        vals.push(v);
    }
    if (vals.len() & 3) != 0 {
        return Err("Base64 数据长度无效".to_string());
    }
    let mut out = Vec::with_capacity((vals.len() / 4) * 3);
    for quad in vals.chunks(4) {
        if quad.len() < 4 || quad[0] >= 64 || quad[1] >= 64 {
            return Err("Base64 编码块损坏".to_string());
        }
        let n0 = u32::from(quad[0]);
        let n1 = u32::from(quad[1]);
        out.push(((n0 << 2) | (n1 >> 4)) as u8);
        if quad[2] < 64 {
            let n2 = u32::from(quad[2]);
            out.push((((n1 & 0x0F) << 4) | (n2 >> 2)) as u8);
            if quad[3] < 64 {
                let n3 = u32::from(quad[3]);
                out.push((((n2 & 0x03) << 6) | n3) as u8);
            }
        }
    }
    Ok(out)
}

// ============================================================================
// Item 20: PCM16 Vocal Isolation Pre-Filter (Mid/Side Gate + Biquads + Limiter)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VocalIsolationReport {
    pub input_path: String,
    pub output_path: String,
    pub sample_rate: u32,
    pub input_channels: u16,
    pub output_channels: u16,
    pub frame_count: usize,
    pub duration_ms: u64,
    pub vocal_presence_ratio: f32,
}

#[derive(Debug, Clone, Copy)]
struct BiquadFilter {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl BiquadFilter {
    fn highpass(sample_rate: f64, freq_hz: f64, q: f64) -> Self {
        let clamped_f = freq_hz.clamp(20.0, (sample_rate * 0.45).max(40.0));
        let omega = 2.0 * PI * clamped_f / sample_rate;
        let cos_w = omega.cos();
        let sin_w = omega.sin();
        let alpha = sin_w / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w) * 0.5) / a0,
            b1: -(1.0 + cos_w) / a0,
            b2: ((1.0 + cos_w) * 0.5) / a0,
            a1: (-2.0 * cos_w) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn peaking_eq(sample_rate: f64, freq_hz: f64, q: f64, gain_db: f64) -> Self {
        let clamped_f = freq_hz.clamp(60.0, (sample_rate * 0.44).max(120.0));
        let a = 10.0_f64.powf(gain_db / 40.0);
        let omega = 2.0 * PI * clamped_f / sample_rate;
        let cos_w = omega.cos();
        let sin_w = omega.sin();
        let alpha = sin_w / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

struct ParsedPcm16Wav<'a> {
    sample_rate: u32,
    channels: u16,
    pcm_data: &'a [u8],
}

fn parse_pcm16_wav_slice(wav_bytes: &[u8]) -> Result<ParsedPcm16Wav<'_>, String> {
    if wav_bytes.len() < 44 || &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return Err("输入不是有效的 RIFF WAVE 音频".to_string());
    }
    let mut audio_format: u16 = 0;
    let mut channels: u16 = 0;
    let mut sample_rate: u32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut pcm_data: Option<&[u8]> = None;

    let mut pos = 12_usize;
    while pos + 8 <= wav_bytes.len() {
        let chunk_id = &wav_bytes[pos..pos + 4];
        let chunk_len = u32::from_le_bytes([
            wav_bytes[pos + 4],
            wav_bytes[pos + 5],
            wav_bytes[pos + 6],
            wav_bytes[pos + 7],
        ]) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(chunk_len).min(wav_bytes.len());
        if chunk_id == b"fmt " && body_end >= body_start + 16 {
            let fmt = &wav_bytes[body_start..body_end];
            audio_format = u16::from_le_bytes([fmt[0], fmt[1]]);
            channels = u16::from_le_bytes([fmt[2], fmt[3]]);
            sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
            bits_per_sample = u16::from_le_bytes([fmt[14], fmt[15]]);
            if audio_format == 0xFFFE && fmt.len() >= 26 {
                audio_format = u16::from_le_bytes([fmt[24], fmt[25]]);
            }
        } else if chunk_id == b"data" {
            pcm_data = Some(&wav_bytes[body_start..body_end]);
            break;
        }
        pos = body_start.saturating_add(chunk_len).saturating_add(chunk_len & 1);
    }

    let data = pcm_data.ok_or_else(|| "WAV 音频缺少 data 采样块".to_string())?;
    if audio_format != 1 || bits_per_sample != 16 || !(1..=2).contains(&channels) || sample_rate == 0
    {
        return Err("人声提纯仅支持 16-bit PCM 单声道或立体声 WAV".to_string());
    }
    Ok(ParsedPcm16Wav {
        sample_rate,
        channels,
        pcm_data: data,
    })
}

fn encode_mono_pcm16_wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len().saturating_mul(2)) as u32;
    let riff_size = data_bytes.saturating_add(36);
    let byte_rate = sample_rate.saturating_mul(2);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Applies stereo Mid `(L+R)/2` vs Side `(L-R)/2` adaptive center-vocal gating, 180 Hz biquad
/// high-pass filtering, 4.2 kHz vocal presence peaking boost, and percussive transient limiting
/// to isolate singing/spoken vocals from heavy stereo BGM accompaniment.
pub fn isolate_vocals_pcm16_wav(input_wav_bytes: &[u8]) -> Result<(Vec<u8>, VocalIsolationReport), String> {
    let parsed = parse_pcm16_wav_slice(input_wav_bytes)?;
    let sr = f64::from(parsed.sample_rate);
    let ch = usize::from(parsed.channels);
    let block_bytes = ch * 2;
    let frame_count = parsed.pcm_data.len() / block_bytes;
    if frame_count == 0 {
        return Err("WAV 音频采样帧为空".to_string());
    }

    let env_coeff = (-1.0 / (0.015 * sr).max(1.0)).exp();
    let gate_smooth = 1.0 - (-1.0 / (0.008 * sr).max(1.0)).exp();
    let fast_coeff = (-1.0 / (0.002 * sr).max(1.0)).exp();
    let slow_coeff = (-1.0 / (0.045 * sr).max(1.0)).exp();

    let mut hp_180 = BiquadFilter::highpass(sr, 180.0, std::f64::consts::FRAC_1_SQRT_2);
    let presence_freq = 4200.0_f64.min(sr * 0.42);
    let mut eq_4k2 = BiquadFilter::peaking_eq(sr, presence_freq, 1.1, 5.2);

    let mut env_m = 0.0_f64;
    let mut env_s = 0.0_f64;
    let mut smoothed_gate = 1.0_f64;
    let mut env_fast = 0.0_f64;
    let mut env_slow = 0.0_f64;

    let mut stage_buf = Vec::with_capacity(frame_count);
    let mut peak_abs = 0.0_f64;
    let mut vocal_ratio_sum = 0.0_f64;

    if ch == 2 {
        for frame in parsed.pcm_data.chunks(4) {
            if frame.len() < 4 {
                break;
            }
            let l = f64::from(i16::from_le_bytes([frame[0], frame[1]])) / 32768.0;
            let r = f64::from(i16::from_le_bytes([frame[2], frame[3]])) / 32768.0;
            let mid = 0.5 * (l + r);
            let side = 0.5 * (l - r);

            env_m = env_coeff * env_m + (1.0 - env_coeff) * mid.abs();
            env_s = env_coeff * env_s + (1.0 - env_coeff) * side.abs();
            let center_ratio = env_m / (env_m + env_s + 1e-6);
            vocal_ratio_sum += center_ratio;

            let target_gate = ((center_ratio - 0.30) / 0.45).clamp(0.06, 1.0);
            smoothed_gate += gate_smooth * (target_gate - smoothed_gate);

            let gated = mid * smoothed_gate;
            let filtered = eq_4k2.process(hp_180.process(gated));

            let abs_f = filtered.abs();
            env_fast = fast_coeff * env_fast + (1.0 - fast_coeff) * abs_f;
            env_slow = slow_coeff * env_slow + (1.0 - slow_coeff) * abs_f;
            let transient_gain = if env_slow > 1e-4 && env_fast > env_slow * 2.2 {
                let excess = (env_fast / env_slow) - 2.2;
                (1.0 / (1.0 + excess * 0.65)).clamp(0.25, 1.0)
            } else {
                1.0
            };

            let limited = (filtered * transient_gain).tanh();
            peak_abs = peak_abs.max(limited.abs());
            stage_buf.push(limited);
        }
    } else {
        for frame in parsed.pcm_data.chunks(2) {
            if frame.len() < 2 {
                break;
            }
            let mono = f64::from(i16::from_le_bytes([frame[0], frame[1]])) / 32768.0;
            vocal_ratio_sum += 1.0;

            let filtered = eq_4k2.process(hp_180.process(mono));
            let abs_f = filtered.abs();
            env_fast = fast_coeff * env_fast + (1.0 - fast_coeff) * abs_f;
            env_slow = slow_coeff * env_slow + (1.0 - slow_coeff) * abs_f;
            let transient_gain = if env_slow > 1e-4 && env_fast > env_slow * 2.2 {
                let excess = (env_fast / env_slow) - 2.2;
                (1.0 / (1.0 + excess * 0.65)).clamp(0.25, 1.0)
            } else {
                1.0
            };

            let limited = (filtered * transient_gain).tanh();
            peak_abs = peak_abs.max(limited.abs());
            stage_buf.push(limited);
        }
    }

    let norm_gain = if peak_abs > 1e-4 {
        (0.76 / peak_abs).clamp(0.5, 6.0)
    } else {
        1.0
    };
    let mut pcm_out = Vec::with_capacity(stage_buf.len());
    for s in stage_buf {
        let clamped = (s * norm_gain).clamp(-0.999, 0.999);
        pcm_out.push((clamped * 32767.0).round() as i16);
    }

    let out_wav = encode_mono_pcm16_wav(parsed.sample_rate, &pcm_out);
    let duration_ms = ((pcm_out.len() as u64).saturating_mul(1000)) / u64::from(parsed.sample_rate);
    let avg_ratio = (vocal_ratio_sum / (pcm_out.len().max(1) as f64)) as f32;

    let report = VocalIsolationReport {
        input_path: String::new(),
        output_path: String::new(),
        sample_rate: parsed.sample_rate,
        input_channels: parsed.channels,
        output_channels: 1,
        frame_count: pcm_out.len(),
        duration_ms,
        vocal_presence_ratio: avg_ratio.clamp(0.0, 1.0),
    };
    Ok((out_wav, report))
}

pub fn isolate_vocals_pcm16_wav_file(
    input_path: &Path,
    output_path: &Path,
) -> Result<VocalIsolationReport, String> {
    let raw = fs::read(input_path).map_err(|e| format!("读取 WAV 音频失败: {e}"))?;
    let (out_wav, mut report) = isolate_vocals_pcm16_wav(&raw)?;
    if let Some(parent) = output_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(output_path, &out_wav).map_err(|e| format!("写入人声提纯 WAV 失败: {e}"))?;
    report.input_path = input_path.to_string_lossy().into_owned();
    report.output_path = output_path.to_string_lossy().into_owned();
    Ok(report)
}

// ============================================================================
// Item 21: Audio Metadata, Cover Art & Embedded Lyrics (MP3 / FLAC / M4A)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioMetadataAndLyrics {
    pub file_path: String,
    pub format: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub lyrics: String,
    pub has_synced_lyrics: bool,
    pub cover_mime: String,
    pub cover_base64: String,
    pub editable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioMetadataUpdate {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub lyrics: Option<String>,
    pub cover_mime: Option<String>,
    pub cover_base64: Option<String>,
    pub clear_cover: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CompanionLyricsMatch {
    pub path: String,
    pub format: String,
    pub source_kind: String,
    pub score: f32,
    pub content: String,
    pub cues: Vec<BilingualSubtitleCue>,
}

fn detect_audio_container_format(path: &Path, bytes: &[u8]) -> &'static str {
    if bytes.len() >= 4 && &bytes[0..4] == b"fLaC" {
        return "flac";
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return "m4a";
    }
    if bytes.len() >= 3 && &bytes[0..3] == b"ID3" {
        return "mp3";
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("mp3") => "mp3",
        Some("flac") => "flac",
        Some("m4a" | "mp4" | "m4b" | "aac") => "m4a",
        _ => "unknown",
    }
}

fn has_lrc_timestamps(text: &str) -> bool {
    text.lines().any(|line| {
        let t = line.trim_start();
        if !t.starts_with('[') {
            return false;
        }
        let bytes = t.as_bytes();
        bytes.len() >= 7
            && bytes[1].is_ascii_digit()
            && bytes[2].is_ascii_digit()
            && bytes[3] == b':'
            && bytes[4].is_ascii_digit()
            && bytes[5].is_ascii_digit()
    })
}

fn detect_image_mime(bytes: &[u8], hint: Option<&str>) -> String {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return "image/png".to_string();
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return "image/jpeg".to_string();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp".to_string();
    }
    hint.map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("image/jpeg")
        .to_string()
}

// --- MP3 ID3v2.3 / ID3v2.4 ---

fn decode_synchsafe_u32(b: [u8; 4]) -> u32 {
    ((u32::from(b[0] & 0x7F)) << 21)
        | ((u32::from(b[1] & 0x7F)) << 14)
        | ((u32::from(b[2] & 0x7F)) << 7)
        | u32::from(b[3] & 0x7F)
}

fn encode_synchsafe_u32(val: u32) -> [u8; 4] {
    [
        ((val >> 21) & 0x7F) as u8,
        ((val >> 14) & 0x7F) as u8,
        ((val >> 7) & 0x7F) as u8,
        (val & 0x7F) as u8,
    ]
}

fn decode_id3_text(encoding: u8, raw: &[u8]) -> String {
    let text = match encoding {
        0 => raw
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| char::from(b))
            .collect::<String>(),
        1 => {
            let (is_le, body) = if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
                (true, &raw[2..])
            } else if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
                (false, &raw[2..])
            } else {
                (true, raw)
            };
            let mut units = Vec::with_capacity(body.len() / 2);
            for pair in body.chunks(2) {
                if pair.len() < 2 {
                    break;
                }
                let u = if is_le {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                };
                if u == 0 {
                    break;
                }
                units.push(u);
            }
            String::from_utf16_lossy(&units)
        }
        2 => {
            let mut units = Vec::with_capacity(raw.len() / 2);
            for pair in raw.chunks(2) {
                if pair.len() < 2 {
                    break;
                }
                let u = u16::from_be_bytes([pair[0], pair[1]]);
                if u == 0 {
                    break;
                }
                units.push(u);
            }
            String::from_utf16_lossy(&units)
        }
        _ => {
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            String::from_utf8_lossy(&raw[..end]).into_owned()
        }
    };
    text.trim_matches('\0').to_string()
}

fn find_id3_terminated_end(encoding: u8, data: &[u8]) -> usize {
    if matches!(encoding, 1 | 2) {
        let mut i = 0_usize;
        while i + 1 < data.len() {
            if data[i] == 0 && data[i + 1] == 0 {
                return i + 2;
            }
            i += 2;
        }
        data.len()
    } else {
        data.iter()
            .position(|&b| b == 0)
            .map_or(data.len(), |p| p + 1)
    }
}

fn format_lrc_timestamp(ms: u64) -> String {
    let mins = ms / 60_000;
    let secs = (ms % 60_000) / 1000;
    let centis = (ms % 1000) / 10;
    format!("[{mins:02}:{secs:02}.{centis:02}]")
}

fn parse_id3_sylt(data: &[u8]) -> String {
    if data.len() < 7 {
        return String::new();
    }
    let enc = data[0];
    let ts_fmt = data[4];
    let desc_end = find_id3_terminated_end(enc, &data[6..]);
    let mut pos = 6 + desc_end;
    let mut out = String::new();
    while pos < data.len() {
        let rest = &data[pos..];
        let term = find_id3_terminated_end(enc, rest);
        if pos + term + 4 > data.len() {
            break;
        }
        let text_slice = if matches!(enc, 1 | 2) {
            &rest[..term.saturating_sub(2)]
        } else {
            &rest[..term.saturating_sub(1)]
        };
        let line = decode_id3_text(enc, text_slice);
        let ts_off = pos + term;
        let raw_ts = u32::from_be_bytes([
            data[ts_off],
            data[ts_off + 1],
            data[ts_off + 2],
            data[ts_off + 3],
        ]);
        let ms = if ts_fmt == 2 {
            u64::from(raw_ts)
        } else {
            u64::from(raw_ts).saturating_mul(26)
        };
        let clean = line.replace(['\r', '\n'], " ");
        if !clean.trim().is_empty() {
            let _ = writeln!(out, "{}{}", format_lrc_timestamp(ms), clean.trim());
        }
        pos = ts_off + 4;
    }
    out.trim_end().to_string()
}

pub fn read_mp3_id3v2_bytes(bytes: &[u8]) -> AudioMetadataAndLyrics {
    let mut meta = AudioMetadataAndLyrics {
        format: "mp3".to_string(),
        editable: true,
        ..Default::default()
    };
    if bytes.len() < 10 || &bytes[0..3] != b"ID3" {
        return meta;
    }
    let version_major = bytes[3];
    if !matches!(version_major, 3 | 4) {
        return meta;
    }
    let flags = bytes[5];
    let tag_size = decode_synchsafe_u32([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize;
    let tag_end = (10 + tag_size).min(bytes.len());
    let mut pos = 10_usize;

    if (flags & 0x40) != 0 && pos + 4 <= tag_end {
        let ext_len = if version_major == 4 {
            decode_synchsafe_u32([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize
        } else {
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize
                + 4
        };
        pos = pos.saturating_add(ext_len).min(tag_end);
    }

    let mut uslt_lyrics = String::new();
    let mut sylt_lyrics = String::new();

    while pos + 10 <= tag_end {
        let frame_id = &bytes[pos..pos + 4];
        if frame_id == [0, 0, 0, 0] {
            break;
        }
        if !frame_id
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            break;
        }
        let raw_size = if version_major == 4 {
            decode_synchsafe_u32([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]) as usize
        } else {
            u32::from_be_bytes([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]) as usize
        };
        if raw_size == 0 || pos + 10 + raw_size > tag_end {
            break;
        }
        let body = &bytes[pos + 10..pos + 10 + raw_size];
        match frame_id {
            b"TIT2" if !body.is_empty() => meta.title = decode_id3_text(body[0], &body[1..]),
            b"TPE1" if !body.is_empty() => meta.artist = decode_id3_text(body[0], &body[1..]),
            b"TALB" if !body.is_empty() => meta.album = decode_id3_text(body[0], &body[1..]),
            b"USLT" if body.len() >= 5 => {
                let enc = body[0];
                let desc_end = find_id3_terminated_end(enc, &body[4..]);
                let text_off = 4 + desc_end;
                if text_off < body.len() {
                    uslt_lyrics = decode_id3_text(enc, &body[text_off..]);
                }
            }
            b"SYLT" if body.len() >= 7 => {
                let parsed = parse_id3_sylt(body);
                if !parsed.is_empty() {
                    sylt_lyrics = parsed;
                }
            }
            b"APIC" if body.len() >= 4 && meta.cover_base64.is_empty() => {
                let enc = body[0];
                if let Some(mime_nul) = body[1..].iter().position(|&b| b == 0) {
                    let mime_raw = String::from_utf8_lossy(&body[1..1 + mime_nul]).into_owned();
                    let pic_type_pos = 1 + mime_nul + 1;
                    if pic_type_pos + 1 < body.len() {
                        let desc_end = find_id3_terminated_end(enc, &body[pic_type_pos + 1..]);
                        let img_off = pic_type_pos + 1 + desc_end;
                        if img_off < body.len() && (body.len() - img_off) <= MAX_COVER_IMAGE_BYTES {
                            let img_bytes = &body[img_off..];
                            meta.cover_mime = detect_image_mime(img_bytes, Some(&mime_raw));
                            meta.cover_base64 = encode_base64_std(img_bytes);
                        }
                    }
                }
            }
            _ => {}
        }
        pos += 10 + raw_size;
    }

    meta.lyrics = if !sylt_lyrics.is_empty() {
        sylt_lyrics
    } else {
        uslt_lyrics
    };
    meta.has_synced_lyrics = has_lrc_timestamps(&meta.lyrics);
    meta
}

fn push_id3v24_frame(out: &mut Vec<u8>, id: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&encode_synchsafe_u32(payload.len() as u32));
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(payload);
}

fn build_id3v24_text_frame(out: &mut Vec<u8>, id: &[u8; 4], text: &str) {
    if text.is_empty() {
        return;
    }
    let mut payload = Vec::with_capacity(1 + text.len());
    payload.push(3); // UTF-8
    payload.extend_from_slice(text.as_bytes());
    push_id3v24_frame(out, id, &payload);
}

fn build_id3v24_uslt_frame(out: &mut Vec<u8>, lyrics: &str) {
    if lyrics.is_empty() {
        return;
    }
    let mut payload = Vec::with_capacity(6 + lyrics.len());
    payload.push(3); // UTF-8
    payload.extend_from_slice(b"und");
    payload.push(0); // empty description NUL
    payload.extend_from_slice(lyrics.as_bytes());
    push_id3v24_frame(out, b"USLT", &payload);
}

fn build_id3v24_sylt_frame(out: &mut Vec<u8>, lyrics: &str) {
    if !has_lrc_timestamps(lyrics) {
        return;
    }
    let cues = parse_subtitle_text(lyrics, "lrc").cues;
    if cues.is_empty() {
        return;
    }
    let mut payload = Vec::with_capacity(8 + lyrics.len());
    payload.push(3); // UTF-8
    payload.extend_from_slice(b"und");
    payload.push(2); // milliseconds timestamp format
    payload.push(1); // lyrics content type
    payload.push(0); // empty description NUL
    for cue in &cues {
        let line = if cue.secondary_text.trim().is_empty() {
            cue.primary_text.trim().to_string()
        } else {
            format!("{} / {}", cue.primary_text.trim(), cue.secondary_text.trim())
        };
        if line.is_empty() {
            continue;
        }
        payload.extend_from_slice(line.as_bytes());
        payload.push(0);
        let ts = cue.start_ms.min(u64::from(u32::MAX)) as u32;
        payload.extend_from_slice(&ts.to_be_bytes());
    }
    push_id3v24_frame(out, b"SYLT", &payload);
}

fn build_id3v24_apic_frame(out: &mut Vec<u8>, mime: &str, image_bytes: &[u8]) {
    if image_bytes.is_empty() {
        return;
    }
    let clean_mime = if mime.trim().is_empty() {
        "image/jpeg"
    } else {
        mime.trim()
    };
    let mut payload = Vec::with_capacity(4 + clean_mime.len() + image_bytes.len());
    payload.push(3); // UTF-8
    payload.extend_from_slice(clean_mime.as_bytes());
    payload.push(0);
    payload.push(3); // Front cover
    payload.push(0); // empty description NUL
    payload.extend_from_slice(image_bytes);
    push_id3v24_frame(out, b"APIC", &payload);
}

pub fn write_mp3_id3v2_bytes(
    original_bytes: &[u8],
    merged: &AudioMetadataAndLyrics,
    cover_bytes: Option<&[u8]>,
) -> Vec<u8> {
    let mut audio_offset = 0_usize;
    let mut preserved_frames: Vec<([u8; 4], Vec<u8>)> = Vec::new();

    if original_bytes.len() >= 10 && &original_bytes[0..3] == b"ID3" {
        let ver = original_bytes[3];
        let flags = original_bytes[5];
        let tag_sz = decode_synchsafe_u32([
            original_bytes[6],
            original_bytes[7],
            original_bytes[8],
            original_bytes[9],
        ]) as usize;
        let tag_end = (10 + tag_sz).min(original_bytes.len());
        audio_offset = tag_end;

        if matches!(ver, 3 | 4) {
            let mut pos = 10_usize;
            if (flags & 0x40) != 0 && pos + 4 <= tag_end {
                let ext = if ver == 4 {
                    decode_synchsafe_u32([
                        original_bytes[pos],
                        original_bytes[pos + 1],
                        original_bytes[pos + 2],
                        original_bytes[pos + 3],
                    ]) as usize
                } else {
                    u32::from_be_bytes([
                        original_bytes[pos],
                        original_bytes[pos + 1],
                        original_bytes[pos + 2],
                        original_bytes[pos + 3],
                    ]) as usize
                        + 4
                };
                pos = pos.saturating_add(ext).min(tag_end);
            }
            while pos + 10 <= tag_end {
                let fid = &original_bytes[pos..pos + 4];
                if fid == [0, 0, 0, 0]
                    || !fid
                        .iter()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                {
                    break;
                }
                let fsz = if ver == 4 {
                    decode_synchsafe_u32([
                        original_bytes[pos + 4],
                        original_bytes[pos + 5],
                        original_bytes[pos + 6],
                        original_bytes[pos + 7],
                    ]) as usize
                } else {
                    u32::from_be_bytes([
                        original_bytes[pos + 4],
                        original_bytes[pos + 5],
                        original_bytes[pos + 6],
                        original_bytes[pos + 7],
                    ]) as usize
                };
                if fsz == 0 || pos + 10 + fsz > tag_end {
                    break;
                }
                if !matches!(fid, b"TIT2" | b"TPE1" | b"TALB" | b"USLT" | b"SYLT" | b"APIC") {
                    preserved_frames.push((
                        [fid[0], fid[1], fid[2], fid[3]],
                        original_bytes[pos + 10..pos + 10 + fsz].to_vec(),
                    ));
                }
                pos += 10 + fsz;
            }
        }
    }

    let mut frames_buf = Vec::new();
    build_id3v24_text_frame(&mut frames_buf, b"TIT2", merged.title.trim());
    build_id3v24_text_frame(&mut frames_buf, b"TPE1", merged.artist.trim());
    build_id3v24_text_frame(&mut frames_buf, b"TALB", merged.album.trim());
    build_id3v24_uslt_frame(&mut frames_buf, merged.lyrics.trim());
    build_id3v24_sylt_frame(&mut frames_buf, merged.lyrics.trim());
    if let Some(cov) = cover_bytes {
        build_id3v24_apic_frame(&mut frames_buf, &merged.cover_mime, cov);
    }
    for (fid, payload) in &preserved_frames {
        push_id3v24_frame(&mut frames_buf, fid, payload);
    }

    let mut out = Vec::with_capacity(10 + frames_buf.len() + original_bytes.len() - audio_offset);
    out.extend_from_slice(b"ID3");
    out.push(4); // ID3v2.4
    out.push(0);
    out.push(0);
    out.extend_from_slice(&encode_synchsafe_u32(frames_buf.len() as u32));
    out.extend_from_slice(&frames_buf);
    out.extend_from_slice(&original_bytes[audio_offset..]);
    out
}

// --- FLAC VorbisComment (type 4) + Picture (type 6) ---

pub fn read_flac_metadata_bytes(bytes: &[u8]) -> AudioMetadataAndLyrics {
    let mut meta = AudioMetadataAndLyrics {
        format: "flac".to_string(),
        editable: true,
        ..Default::default()
    };
    if bytes.len() < 8 || &bytes[0..4] != b"fLaC" {
        return meta;
    }
    let mut pos = 4_usize;
    while pos + 4 <= bytes.len() {
        let header = bytes[pos];
        let is_last = (header & 0x80) != 0;
        let block_type = header & 0x7F;
        let block_len = ((usize::from(bytes[pos + 1])) << 16)
            | ((usize::from(bytes[pos + 2])) << 8)
            | usize::from(bytes[pos + 3]);
        pos += 4;
        if pos + block_len > bytes.len() {
            break;
        }
        let body = &bytes[pos..pos + block_len];
        if block_type == 4 && body.len() >= 8 {
            let vendor_len = u32::from_le_bytes([body[0], body[1], body[2], body[3]]) as usize;
            let count_off = 4_usize.saturating_add(vendor_len);
            if count_off + 4 <= body.len() {
                let count = u32::from_le_bytes([
                    body[count_off],
                    body[count_off + 1],
                    body[count_off + 2],
                    body[count_off + 3],
                ]) as usize;
                let mut cur = count_off + 4;
                for _ in 0..count.min(4096) {
                    if cur + 4 > body.len() {
                        break;
                    }
                    let clen = u32::from_le_bytes([
                        body[cur],
                        body[cur + 1],
                        body[cur + 2],
                        body[cur + 3],
                    ]) as usize;
                    cur += 4;
                    if cur + clen > body.len() {
                        break;
                    }
                    let entry = String::from_utf8_lossy(&body[cur..cur + clen]);
                    if let Some((k, v)) = entry.split_once('=') {
                        match k.trim().to_ascii_uppercase().as_str() {
                            "TITLE" => meta.title = v.trim().to_string(),
                            "ARTIST" => meta.artist = v.trim().to_string(),
                            "ALBUM" => meta.album = v.trim().to_string(),
                            "LYRICS" | "UNSYNCEDLYRICS"
                                if meta.lyrics.is_empty() || has_lrc_timestamps(v) =>
                            {
                                meta.lyrics = v.trim().to_string();
                            }
                            _ => {}
                        }
                    }
                    cur += clen;
                }
            }
        } else if block_type == 6 && body.len() >= 32 && meta.cover_base64.is_empty() {
            let mime_len = u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize;
            let desc_off = 8_usize.saturating_add(mime_len);
            if desc_off + 4 <= body.len() {
                let mime_raw = String::from_utf8_lossy(&body[8..desc_off]).into_owned();
                let desc_len = u32::from_be_bytes([
                    body[desc_off],
                    body[desc_off + 1],
                    body[desc_off + 2],
                    body[desc_off + 3],
                ]) as usize;
                let dim_off = desc_off.saturating_add(4).saturating_add(desc_len);
                let data_len_off = dim_off.saturating_add(16);
                if data_len_off + 4 <= body.len() {
                    let img_len = u32::from_be_bytes([
                        body[data_len_off],
                        body[data_len_off + 1],
                        body[data_len_off + 2],
                        body[data_len_off + 3],
                    ]) as usize;
                    let img_off = data_len_off + 4;
                    if img_off + img_len <= body.len() && img_len <= MAX_COVER_IMAGE_BYTES {
                        let img = &body[img_off..img_off + img_len];
                        meta.cover_mime = detect_image_mime(img, Some(&mime_raw));
                        meta.cover_base64 = encode_base64_std(img);
                    }
                }
            }
        }
        pos += block_len;
        if is_last {
            break;
        }
    }
    meta.has_synced_lyrics = has_lrc_timestamps(&meta.lyrics);
    meta
}

fn build_flac_vorbis_comment_block(
    vendor: &str,
    preserved: &[(String, String)],
    merged: &AudioMetadataAndLyrics,
) -> Vec<u8> {
    let mut entries: Vec<String> = Vec::new();
    for (k, v) in preserved {
        entries.push(format!("{k}={v}"));
    }
    if !merged.title.trim().is_empty() {
        entries.push(format!("TITLE={}", merged.title.trim()));
    }
    if !merged.artist.trim().is_empty() {
        entries.push(format!("ARTIST={}", merged.artist.trim()));
    }
    if !merged.album.trim().is_empty() {
        entries.push(format!("ALBUM={}", merged.album.trim()));
    }
    if !merged.lyrics.trim().is_empty() {
        entries.push(format!("LYRICS={}", merged.lyrics.trim()));
    }
    let vendor_bytes = if vendor.is_empty() {
        b"PinShotAudioTagger".as_slice()
    } else {
        vendor.as_bytes()
    };
    let mut body = Vec::new();
    body.extend_from_slice(&(vendor_bytes.len() as u32).to_le_bytes());
    body.extend_from_slice(vendor_bytes);
    body.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for ent in &entries {
        body.extend_from_slice(&(ent.len() as u32).to_le_bytes());
        body.extend_from_slice(ent.as_bytes());
    }
    body
}

fn build_flac_picture_block(mime: &str, image_bytes: &[u8]) -> Vec<u8> {
    let clean_mime = if mime.trim().is_empty() {
        "image/jpeg"
    } else {
        mime.trim()
    };
    let mut body = Vec::with_capacity(32 + clean_mime.len() + image_bytes.len());
    body.extend_from_slice(&3_u32.to_be_bytes()); // Cover (front)
    body.extend_from_slice(&(clean_mime.len() as u32).to_be_bytes());
    body.extend_from_slice(clean_mime.as_bytes());
    body.extend_from_slice(&0_u32.to_be_bytes()); // description len
    body.extend_from_slice(&0_u32.to_be_bytes()); // width
    body.extend_from_slice(&0_u32.to_be_bytes()); // height
    body.extend_from_slice(&0_u32.to_be_bytes()); // color depth
    body.extend_from_slice(&0_u32.to_be_bytes()); // indexed colors
    body.extend_from_slice(&(image_bytes.len() as u32).to_be_bytes());
    body.extend_from_slice(image_bytes);
    body
}

pub fn write_flac_metadata_bytes(
    original_bytes: &[u8],
    merged: &AudioMetadataAndLyrics,
    cover_bytes: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    if original_bytes.len() < 8 || &original_bytes[0..4] != b"fLaC" {
        return Err("不是有效的 FLAC 音频文件".to_string());
    }
    let mut blocks: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut vendor = String::new();
    let mut preserved_comments: Vec<(String, String)> = Vec::new();
    let mut pos = 4_usize;

    while pos + 4 <= original_bytes.len() {
        let header = original_bytes[pos];
        let is_last = (header & 0x80) != 0;
        let block_type = header & 0x7F;
        let block_len = ((usize::from(original_bytes[pos + 1])) << 16)
            | ((usize::from(original_bytes[pos + 2])) << 8)
            | usize::from(original_bytes[pos + 3]);
        pos += 4;
        if pos + block_len > original_bytes.len() {
            return Err("FLAC 元数据块长度损坏".to_string());
        }
        let body = &original_bytes[pos..pos + block_len];
        if block_type == 4 && body.len() >= 8 {
            let vlen = u32::from_le_bytes([body[0], body[1], body[2], body[3]]) as usize;
            let count_off = 4_usize.saturating_add(vlen);
            if count_off + 4 <= body.len() {
                vendor = String::from_utf8_lossy(&body[4..count_off]).into_owned();
                let cnt = u32::from_le_bytes([
                    body[count_off],
                    body[count_off + 1],
                    body[count_off + 2],
                    body[count_off + 3],
                ]) as usize;
                let mut cur = count_off + 4;
                for _ in 0..cnt.min(4096) {
                    if cur + 4 > body.len() {
                        break;
                    }
                    let clen = u32::from_le_bytes([
                        body[cur],
                        body[cur + 1],
                        body[cur + 2],
                        body[cur + 3],
                    ]) as usize;
                    cur += 4;
                    if cur + clen > body.len() {
                        break;
                    }
                    let ent = String::from_utf8_lossy(&body[cur..cur + clen]);
                    if let Some((k, v)) = ent.split_once('=') {
                        let up = k.trim().to_ascii_uppercase();
                        if !matches!(up.as_str(), "TITLE" | "ARTIST" | "ALBUM" | "LYRICS" | "UNSYNCEDLYRICS") {
                            preserved_comments.push((k.trim().to_string(), v.to_string()));
                        }
                    }
                    cur += clen;
                }
            }
        } else if block_type != 6 && block_type != 1 {
            blocks.push((block_type, body.to_vec()));
        }
        pos += block_len;
        if is_last {
            break;
        }
    }

    let vorbis_body = build_flac_vorbis_comment_block(&vendor, &preserved_comments, merged);
    if vorbis_body.len() > 0x00FF_FFFF {
        return Err("FLAC 标签数据超过单块上限".to_string());
    }
    blocks.push((4, vorbis_body));
    if let Some(cov) = cover_bytes {
        let pic_body = build_flac_picture_block(&merged.cover_mime, cov);
        if pic_body.len() > 0x00FF_FFFF {
            return Err("封面图片体积超过 FLAC 单块 16MB 上限".to_string());
        }
        blocks.push((6, pic_body));
    }

    let mut out = Vec::with_capacity(original_bytes.len() + 4096);
    out.extend_from_slice(b"fLaC");
    let total = blocks.len();
    for (idx, (btype, body)) in blocks.into_iter().enumerate() {
        let last_flag = if idx + 1 == total { 0x80 } else { 0x00 };
        let len = body.len() as u32;
        out.push(last_flag | (btype & 0x7F));
        out.push(((len >> 16) & 0xFF) as u8);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
        out.extend_from_slice(&body);
    }
    out.extend_from_slice(&original_bytes[pos..]);
    Ok(out)
}

// --- M4A / MP4 (moov/udta/meta/ilst) ---

struct Mp4BoxSlice<'a> {
    kind: [u8; 4],
    start: usize,
    end: usize,
    body: &'a [u8],
}

fn iter_mp4_boxes(buf: &[u8]) -> Vec<Mp4BoxSlice<'_>> {
    let mut out = Vec::new();
    let mut pos = 0_usize;
    while pos + 8 <= buf.len() {
        let sz32 = u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
        let kind = [buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]];
        let (hdr, box_len) = if sz32 == 1 {
            if pos + 16 > buf.len() {
                break;
            }
            let sz64 = u64::from_be_bytes([
                buf[pos + 8],
                buf[pos + 9],
                buf[pos + 10],
                buf[pos + 11],
                buf[pos + 12],
                buf[pos + 13],
                buf[pos + 14],
                buf[pos + 15],
            ]) as usize;
            (16_usize, sz64)
        } else if sz32 == 0 {
            (8_usize, buf.len() - pos)
        } else {
            (8_usize, sz32 as usize)
        };
        if box_len < hdr || pos + box_len > buf.len() {
            break;
        }
        out.push(Mp4BoxSlice {
            kind,
            start: pos,
            end: pos + box_len,
            body: &buf[pos + hdr..pos + box_len],
        });
        pos += box_len;
    }
    out
}

fn wrap_mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let total = (8_usize + body.len()) as u32;
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

const ATOM_NAM: [u8; 4] = [0xA9, b'n', b'a', b'm'];
const ATOM_ART: [u8; 4] = [0xA9, b'A', b'R', b'T'];
const ATOM_ALB: [u8; 4] = [0xA9, b'a', b'l', b'b'];
const ATOM_LYR: [u8; 4] = [0xA9, b'l', b'y', b'r'];
const ATOM_COVR: [u8; 4] = *b"covr";

pub fn read_m4a_metadata_bytes(bytes: &[u8]) -> AudioMetadataAndLyrics {
    let mut meta = AudioMetadataAndLyrics {
        format: "m4a".to_string(),
        editable: true,
        ..Default::default()
    };
    let top = iter_mp4_boxes(bytes);
    let Some(moov) = top.iter().find(|b| b.kind == *b"moov") else {
        return meta;
    };
    let moov_children = iter_mp4_boxes(moov.body);
    let Some(udta) = moov_children.iter().find(|b| b.kind == *b"udta") else {
        return meta;
    };
    let udta_children = iter_mp4_boxes(udta.body);
    let Some(meta_box) = udta_children.iter().find(|b| b.kind == *b"meta") else {
        return meta;
    };
    if meta_box.body.len() < 4 {
        return meta;
    }
    let meta_children = iter_mp4_boxes(&meta_box.body[4..]);
    let Some(ilst) = meta_children.iter().find(|b| b.kind == *b"ilst") else {
        return meta;
    };

    for item in iter_mp4_boxes(ilst.body) {
        let sub = iter_mp4_boxes(item.body);
        let Some(data_box) = sub.iter().find(|b| b.kind == *b"data") else {
            continue;
        };
        if data_box.body.len() < 8 {
            continue;
        }
        let type_indicator = u32::from_be_bytes([
            data_box.body[0],
            data_box.body[1],
            data_box.body[2],
            data_box.body[3],
        ]);
        let payload = &data_box.body[8..];
        if item.kind == ATOM_NAM {
            meta.title = String::from_utf8_lossy(payload).trim().to_string();
        } else if item.kind == ATOM_ART {
            meta.artist = String::from_utf8_lossy(payload).trim().to_string();
        } else if item.kind == ATOM_ALB {
            meta.album = String::from_utf8_lossy(payload).trim().to_string();
        } else if item.kind == ATOM_LYR {
            meta.lyrics = String::from_utf8_lossy(payload).trim().to_string();
        } else if item.kind == ATOM_COVR
            && meta.cover_base64.is_empty()
            && payload.len() <= MAX_COVER_IMAGE_BYTES
        {
            let hint = if type_indicator == 14 {
                "image/png"
            } else {
                "image/jpeg"
            };
            meta.cover_mime = detect_image_mime(payload, Some(hint));
            meta.cover_base64 = encode_base64_std(payload);
        }
    }
    meta.has_synced_lyrics = has_lrc_timestamps(&meta.lyrics);
    meta
}

fn build_mp4_ilst_text_item(atom: &[u8; 4], value: &str) -> Vec<u8> {
    let mut data_body = Vec::with_capacity(8 + value.len());
    data_body.extend_from_slice(&1_u32.to_be_bytes()); // UTF-8
    data_body.extend_from_slice(&0_u32.to_be_bytes()); // locale
    data_body.extend_from_slice(value.as_bytes());
    let data_box = wrap_mp4_box(b"data", &data_body);
    wrap_mp4_box(atom, &data_box)
}

fn build_mp4_ilst_cover_item(mime: &str, image_bytes: &[u8]) -> Vec<u8> {
    let type_code: u32 = if mime.contains("png") { 14 } else { 13 };
    let mut data_body = Vec::with_capacity(8 + image_bytes.len());
    data_body.extend_from_slice(&type_code.to_be_bytes());
    data_body.extend_from_slice(&0_u32.to_be_bytes());
    data_body.extend_from_slice(image_bytes);
    let data_box = wrap_mp4_box(b"data", &data_body);
    wrap_mp4_box(&ATOM_COVR, &data_box)
}

fn adjust_mp4_chunk_offsets_in_place(buf: &mut [u8], delta: i64) {
    if delta == 0 {
        return;
    }
    let mut pos = 0_usize;
    while pos + 8 <= buf.len() {
        let sz32 = u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
        let kind = [buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]];
        let (hdr, box_len) = if sz32 == 1 {
            if pos + 16 > buf.len() {
                break;
            }
            let sz64 = u64::from_be_bytes([
                buf[pos + 8],
                buf[pos + 9],
                buf[pos + 10],
                buf[pos + 11],
                buf[pos + 12],
                buf[pos + 13],
                buf[pos + 14],
                buf[pos + 15],
            ]) as usize;
            (16_usize, sz64)
        } else if sz32 == 0 {
            (8_usize, buf.len() - pos)
        } else {
            (8_usize, sz32 as usize)
        };
        if box_len < hdr || pos + box_len > buf.len() {
            break;
        }
        let body = &mut buf[pos + hdr..pos + box_len];
        if matches!(&kind, b"trak" | b"mdia" | b"minf" | b"stbl") {
            adjust_mp4_chunk_offsets_in_place(body, delta);
        } else if &kind == b"stco" && body.len() >= 8 {
            let count = u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize;
            let avail = body.len().saturating_sub(8) / 4;
            for entry in body[8..8 + count.min(avail) * 4].chunks_mut(4) {
                let cur = i64::from(u32::from_be_bytes([entry[0], entry[1], entry[2], entry[3]]));
                let next = (cur + delta).clamp(0, i64::from(u32::MAX)) as u32;
                entry.copy_from_slice(&next.to_be_bytes());
            }
        } else if &kind == b"co64" && body.len() >= 8 {
            let count = u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize;
            let avail = body.len().saturating_sub(8) / 8;
            for entry in body[8..8 + count.min(avail) * 8].chunks_mut(8) {
                let cur = u64::from_be_bytes([
                    entry[0], entry[1], entry[2], entry[3], entry[4], entry[5], entry[6], entry[7],
                ]);
                let next = if delta >= 0 {
                    cur.saturating_add(delta as u64)
                } else {
                    cur.saturating_sub(delta.unsigned_abs())
                };
                entry.copy_from_slice(&next.to_be_bytes());
            }
        }
        pos += box_len;
    }
}

pub fn write_m4a_metadata_bytes(
    original_bytes: &[u8],
    merged: &AudioMetadataAndLyrics,
    cover_bytes: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let top = iter_mp4_boxes(original_bytes);
    let moov = top
        .iter()
        .find(|b| b.kind == *b"moov")
        .ok_or_else(|| "M4A/MP4 文件缺少 moov 容器头".to_string())?;
    let mdat_pos = top
        .iter()
        .find(|b| b.kind == *b"mdat")
        .map_or(usize::MAX, |b| b.start);

    let moov_children = iter_mp4_boxes(moov.body);
    let mut new_moov_body = Vec::with_capacity(moov.body.len() + 2048);
    let mut existing_udta_other: Vec<u8> = Vec::new();
    let mut existing_meta_other: Vec<u8> = Vec::new();
    let mut existing_ilst_other: Vec<u8> = Vec::new();
    let mut has_hdlr = false;

    for child in &moov_children {
        if child.kind != *b"udta" {
            new_moov_body.extend_from_slice(&moov.body[child.start..child.end]);
            continue;
        }
        for uchild in iter_mp4_boxes(child.body) {
            if uchild.kind != *b"meta" {
                existing_udta_other.extend_from_slice(&child.body[uchild.start..uchild.end]);
                continue;
            }
            if uchild.body.len() < 4 {
                continue;
            }
            for mchild in iter_mp4_boxes(&uchild.body[4..]) {
                if mchild.kind == *b"ilst" {
                    for ichild in iter_mp4_boxes(mchild.body) {
                        if ichild.kind != ATOM_NAM
                            && ichild.kind != ATOM_ART
                            && ichild.kind != ATOM_ALB
                            && ichild.kind != ATOM_LYR
                            && ichild.kind != ATOM_COVR
                        {
                            existing_ilst_other
                                .extend_from_slice(&mchild.body[ichild.start..ichild.end]);
                        }
                    }
                } else {
                    if mchild.kind == *b"hdlr" {
                        has_hdlr = true;
                    }
                    existing_meta_other
                        .extend_from_slice(&uchild.body[4 + mchild.start..4 + mchild.end]);
                }
            }
        }
    }

    let mut ilst_body = existing_ilst_other;
    if !merged.title.trim().is_empty() {
        ilst_body.extend_from_slice(&build_mp4_ilst_text_item(&ATOM_NAM, merged.title.trim()));
    }
    if !merged.artist.trim().is_empty() {
        ilst_body.extend_from_slice(&build_mp4_ilst_text_item(&ATOM_ART, merged.artist.trim()));
    }
    if !merged.album.trim().is_empty() {
        ilst_body.extend_from_slice(&build_mp4_ilst_text_item(&ATOM_ALB, merged.album.trim()));
    }
    if !merged.lyrics.trim().is_empty() {
        ilst_body.extend_from_slice(&build_mp4_ilst_text_item(&ATOM_LYR, merged.lyrics.trim()));
    }
    if let Some(cov) = cover_bytes {
        ilst_body.extend_from_slice(&build_mp4_ilst_cover_item(&merged.cover_mime, cov));
    }

    let mut meta_body = vec![0, 0, 0, 0]; // version + flags
    if !has_hdlr {
        // Minimal standard mdir/appl handler box required by QuickTime/iTunes parsers
        let mut hdlr = Vec::with_capacity(25);
        hdlr.extend_from_slice(&0_u32.to_be_bytes());
        hdlr.extend_from_slice(&0_u32.to_be_bytes());
        hdlr.extend_from_slice(b"mdir");
        hdlr.extend_from_slice(b"appl");
        hdlr.extend_from_slice(&0_u32.to_be_bytes());
        hdlr.extend_from_slice(&0_u32.to_be_bytes());
        hdlr.push(0);
        meta_body.extend_from_slice(&wrap_mp4_box(b"hdlr", &hdlr));
    }
    meta_body.extend_from_slice(&existing_meta_other);
    meta_body.extend_from_slice(&wrap_mp4_box(b"ilst", &ilst_body));

    let mut udta_body = existing_udta_other;
    udta_body.extend_from_slice(&wrap_mp4_box(b"meta", &meta_body));
    new_moov_body.extend_from_slice(&wrap_mp4_box(b"udta", &udta_body));

    let old_moov_len = moov.end - moov.start;
    let new_moov_len = 8 + new_moov_body.len();
    let delta = (new_moov_len as i64) - (old_moov_len as i64);
    if moov.start < mdat_pos && delta != 0 {
        adjust_mp4_chunk_offsets_in_place(&mut new_moov_body, delta);
    }

    let new_moov = wrap_mp4_box(b"moov", &new_moov_body);
    let mut out = Vec::with_capacity(original_bytes.len().saturating_add(new_moov_len));
    out.extend_from_slice(&original_bytes[..moov.start]);
    out.extend_from_slice(&new_moov);
    out.extend_from_slice(&original_bytes[moov.end..]);
    Ok(out)
}

/// Reads local audio tags (`title`, `artist`, `album`), embedded cover art, and embedded lyrics
/// from MP3 (ID3v2.3/v2.4), FLAC (VorbisComment/Picture), or M4A/MP4 (`moov/udta/meta/ilst`).
pub fn read_audio_metadata_and_lyrics(file_path: &Path) -> Result<AudioMetadataAndLyrics, String> {
    let stat = fs::metadata(file_path).map_err(|e| format!("无法访问音频文件: {e}"))?;
    if !stat.is_file() {
        return Err("目标路径不是有效的本地音频文件".to_string());
    }
    if stat.len() > MAX_AUDIO_TAG_FILE_BYTES {
        return Err("音频文件体积超出标签读写上限 (512 MB)".to_string());
    }
    let bytes = fs::read(file_path).map_err(|e| format!("读取音频文件失败: {e}"))?;
    let fmt = detect_audio_container_format(file_path, &bytes);
    let mut meta = match fmt {
        "mp3" => read_mp3_id3v2_bytes(&bytes),
        "flac" => read_flac_metadata_bytes(&bytes),
        "m4a" => read_m4a_metadata_bytes(&bytes),
        _ => AudioMetadataAndLyrics {
            format: fmt.to_string(),
            editable: false,
            ..Default::default()
        },
    };
    meta.file_path = file_path.to_string_lossy().into_owned();
    Ok(meta)
}

/// Updates audio tags, embedded cover art, and embedded lyrics atomically (temp file + rename)
/// for MP3 (ID3v2.4), FLAC, and M4A/MP4 files.
pub fn write_audio_metadata_and_lyrics(
    file_path: &Path,
    update: &AudioMetadataUpdate,
) -> Result<AudioMetadataAndLyrics, String> {
    let stat = fs::metadata(file_path).map_err(|e| format!("无法访问音频文件: {e}"))?;
    if !stat.is_file() {
        return Err("目标路径不是有效的本地音频文件".to_string());
    }
    if stat.len() > MAX_AUDIO_TAG_FILE_BYTES {
        return Err("音频文件体积超出标签写入上限 (512 MB)".to_string());
    }
    let original = fs::read(file_path).map_err(|e| format!("读取音频文件失败: {e}"))?;
    let fmt = detect_audio_container_format(file_path, &original);
    if !matches!(fmt, "mp3" | "flac" | "m4a") {
        return Err("当前仅支持离线写入 MP3、FLAC、M4A/MP4 音频标签与内嵌歌词".to_string());
    }

    let mut merged = match fmt {
        "mp3" => read_mp3_id3v2_bytes(&original),
        "flac" => read_flac_metadata_bytes(&original),
        "m4a" => read_m4a_metadata_bytes(&original),
        _ => unreachable!(),
    };
    if let Some(ref t) = update.title {
        merged.title = t.trim().to_string();
    }
    if let Some(ref a) = update.artist {
        merged.artist = a.trim().to_string();
    }
    if let Some(ref al) = update.album {
        merged.album = al.trim().to_string();
    }
    if let Some(ref lyr) = update.lyrics {
        merged.lyrics = lyr.replace("\r\n", "\n").trim().to_string();
    }

    let cover_bytes: Option<Vec<u8>> = if update.clear_cover {
        merged.cover_base64.clear();
        merged.cover_mime.clear();
        None
    } else if let Some(ref b64) = update.cover_base64 {
        let trimmed = b64.trim();
        if trimmed.is_empty() {
            merged.cover_base64.clear();
            merged.cover_mime.clear();
            None
        } else {
            let decoded = decode_base64_std(trimmed)?;
            if decoded.len() > MAX_COVER_IMAGE_BYTES {
                return Err("封面图片体积超过 16 MB 限制".to_string());
            }
            merged.cover_mime = detect_image_mime(&decoded, update.cover_mime.as_deref());
            merged.cover_base64 = encode_base64_std(&decoded);
            Some(decoded)
        }
    } else if !merged.cover_base64.is_empty() {
        decode_base64_std(&merged.cover_base64).ok()
    } else {
        None
    };

    let rewritten = match fmt {
        "mp3" => write_mp3_id3v2_bytes(&original, &merged, cover_bytes.as_deref()),
        "flac" => write_flac_metadata_bytes(&original, &merged, cover_bytes.as_deref())?,
        "m4a" => write_m4a_metadata_bytes(&original, &merged, cover_bytes.as_deref())?,
        _ => unreachable!(),
    };

    let parent = file_path.parent().unwrap_or_else(|| Path::new("."));
    let fname = file_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("audio");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_path = parent.join(format!(".{fname}.{stamp}.tagtmp"));
    fs::write(&tmp_path, &rewritten).map_err(|e| format!("写入临时音频标签文件失败: {e}"))?;
    if let Err(err) = fs::rename(&tmp_path, file_path) {
        // On Windows, fs::rename may fail if target exists; fall back to direct overwrite then clean tmp
        if let Err(w_err) = fs::write(file_path, &rewritten) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("保存音频标签失败: {err} / {w_err}"));
        }
        let _ = fs::remove_file(&tmp_path);
    }

    merged.file_path = file_path.to_string_lossy().into_owned();
    merged.has_synced_lyrics = has_lrc_timestamps(&merged.lyrics);
    Ok(merged)
}

fn normalize_match_tokens(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_alphanumeric() || ('\u{4E00}'..='\u{9FFF}').contains(c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn collect_lyrics_files_in_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        let Ok(sm) = fs::symlink_metadata(&p) else {
            continue;
        };
        if sm.file_type().is_symlink() || !sm.is_file() || sm.len() > MAX_COMPANION_LYRICS_BYTES {
            continue;
        }
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("lrc") || ext.eq_ignore_ascii_case("srt") {
                out.push(p);
            }
        }
    }
}

/// Automatically matches embedded lyrics or companion `.lrc`/`.srt` files in the same folder
/// and optional lyrics cache directory by filename stem, title/artist metadata, and duration.
pub fn find_companion_lyrics(
    audio_path: &Path,
    lyrics_cache_dir: Option<&Path>,
    title_hint: &str,
    artist_hint: &str,
    duration_ms: u64,
) -> Option<CompanionLyricsMatch> {
    let mut best: Option<CompanionLyricsMatch> = None;

    let mut effective_title = title_hint.trim().to_string();
    let mut effective_artist = artist_hint.trim().to_string();

    // 1. Check embedded lyrics inside MP3 / FLAC / M4A tags first
    if let Ok(meta) = read_audio_metadata_and_lyrics(audio_path) {
        if effective_title.is_empty() && !meta.title.is_empty() {
            effective_title = meta.title.clone();
        }
        if effective_artist.is_empty() && !meta.artist.is_empty() {
            effective_artist = meta.artist.clone();
        }
        if !meta.lyrics.trim().is_empty() && meta.has_synced_lyrics {
            let cues = parse_subtitle_text(&meta.lyrics, "lrc").cues;
            if !cues.is_empty() {
                best = Some(CompanionLyricsMatch {
                    path: audio_path.to_string_lossy().into_owned(),
                    format: "lrc".to_string(),
                    source_kind: "embedded".to_string(),
                    score: 120.0,
                    content: meta.lyrics,
                    cues,
                });
            }
        }
    }

    // 2. Scan same directory (+ optional `lyrics/` subdirectory) & lyrics cache
    let stem = audio_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let norm_stem = normalize_match_tokens(stem);
    let norm_title = normalize_match_tokens(&effective_title);
    let norm_artist = normalize_match_tokens(&effective_artist);

    let mut candidates: Vec<(PathBuf, &'static str)> = Vec::new();
    if let Some(parent) = audio_path.parent() {
        let mut same = Vec::new();
        collect_lyrics_files_in_dir(parent, &mut same);
        for p in same {
            candidates.push((p, "same_dir"));
        }
        let sub_lyrics = parent.join("lyrics");
        if sub_lyrics.is_dir() {
            let mut sub = Vec::new();
            collect_lyrics_files_in_dir(&sub_lyrics, &mut sub);
            for p in sub {
                candidates.push((p, "same_dir"));
            }
        }
    }
    if let Some(cache_dir) = lyrics_cache_dir {
        if cache_dir.is_dir() {
            let mut cached = Vec::new();
            collect_lyrics_files_in_dir(cache_dir, &mut cached);
            for p in cached {
                candidates.push((p, "lyrics_cache"));
            }
        }
    }

    for (cand_path, src_kind) in candidates {
        let cand_stem = cand_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let norm_cand = normalize_match_tokens(cand_stem);
        if norm_cand.is_empty() {
            continue;
        }
        let mut score = 0.0_f32;
        if !stem.is_empty() && cand_stem.eq_ignore_ascii_case(stem) {
            score += 110.0;
        } else if !norm_stem.is_empty() && norm_cand == norm_stem {
            score += 95.0;
        } else if !norm_title.is_empty()
            && (norm_cand == norm_title
                || norm_cand.contains(&norm_title)
                || norm_title.contains(&norm_cand))
        {
            score += 65.0;
            if !norm_artist.is_empty() && norm_cand.contains(&norm_artist) {
                score += 30.0;
            }
        } else if !norm_stem.is_empty()
            && norm_stem.len() >= 4
            && (norm_cand.contains(&norm_stem) || norm_stem.contains(&norm_cand))
        {
            score += 55.0;
        } else {
            continue;
        }

        let ext = cand_path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "lrc".to_string());
        if ext == "lrc" {
            score += 12.0;
        }
        if src_kind == "same_dir" {
            score += 15.0;
        }

        let Ok(raw_bytes) = fs::read(&cand_path) else {
            continue;
        };
        let content = String::from_utf8_lossy(&raw_bytes).into_owned();
        let cues = parse_subtitle_text(&content, &ext).cues;
        if cues.is_empty() {
            continue;
        }
        if duration_ms > 15_000 {
            let last_ms = cues.last().map_or(0, |c| c.end_ms);
            if last_ms > 0 {
                let diff = last_ms.abs_diff(duration_ms);
                if diff <= 25_000 {
                    score += 15.0;
                } else if last_ms > duration_ms.saturating_add(120_000) {
                    score -= 25.0;
                }
            }
        }
        if best.as_ref().is_none_or(|b| score > b.score) {
            best = Some(CompanionLyricsMatch {
                path: cand_path.to_string_lossy().into_owned(),
                format: ext,
                source_kind: src_kind.to_string(),
                score,
                content,
                cues,
            });
        }
    }

    best
}

// ============================================================================
// Item 22: Blu-ray PGS (.sup) & DVD VobSub (.idx/.sub) Bitmap Subtitle Decoder
// ============================================================================

#[derive(Debug, Clone)]
pub struct DecodedBitmapSubtitleCue {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BitmapSubtitleCuePayload {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub png_base64: String,
}

#[derive(Debug, Clone, Copy)]
struct PgsCompositionObject {
    object_id: u16,
    x: u16,
    y: u16,
}

#[derive(Debug, Clone, Default)]
struct PgsObjectBuffer {
    width: u16,
    height: u16,
    rle_data: Vec<u8>,
}

fn pgs_ycbcra_to_rgba(y: u8, cr: u8, cb: u8, a: u8) -> [u8; 4] {
    let yf = f32::from(y) - 16.0;
    let cbf = f32::from(cb) - 128.0;
    let crf = f32::from(cr) - 128.0;
    let r = (1.164 * yf + 1.793 * crf).clamp(0.0, 255.0).round() as u8;
    let g = (1.164 * yf - 0.213 * cbf - 0.533 * crf)
        .clamp(0.0, 255.0)
        .round() as u8;
    let b = (1.164 * yf + 2.112 * cbf).clamp(0.0, 255.0).round() as u8;
    [r, g, b, a]
}

fn decode_pgs_rle(rle: &[u8], width: usize, height: usize, palette: &[[u8; 4]; 256]) -> Vec<u8> {
    let mut rgba = vec![0_u8; width.saturating_mul(height).saturating_mul(4)];
    let mut x = 0_usize;
    let mut y = 0_usize;
    let mut i = 0_usize;

    while i < rle.len() && y < height {
        let b0 = rle[i];
        i += 1;
        let (count, color_idx) = if b0 != 0 {
            (1_usize, usize::from(b0))
        } else {
            if i >= rle.len() {
                break;
            }
            let b1 = rle[i];
            i += 1;
            if b1 == 0 {
                // End of scanline
                x = 0;
                y += 1;
                continue;
            }
            let flag = b1 & 0xC0;
            let low6 = usize::from(b1 & 0x3F);
            match flag {
                0x00 => (low6, 0),
                0x40 => {
                    if i >= rle.len() {
                        break;
                    }
                    let next = usize::from(rle[i]);
                    i += 1;
                    ((low6 << 8) | next, 0)
                }
                0x80 => {
                    if i >= rle.len() {
                        break;
                    }
                    let color = usize::from(rle[i]);
                    i += 1;
                    (low6, color)
                }
                _ => {
                    if i + 1 >= rle.len() {
                        break;
                    }
                    let len_lo = usize::from(rle[i]);
                    let color = usize::from(rle[i + 1]);
                    i += 2;
                    ((low6 << 8) | len_lo, color)
                }
            }
        };

        let px = palette[color_idx & 0xFF];
        for _ in 0..count {
            if x >= width {
                break;
            }
            let off = (y * width + x) * 4;
            if off + 4 <= rgba.len() {
                rgba[off..off + 4].copy_from_slice(&px);
            }
            x += 1;
        }
    }
    rgba
}

/// Parses a Blu-ray PGS (`.sup`) binary stream (`"PG"` 0x5047 header, 90 kHz PTS/DTS,
/// `0x14` PDS palette, `0x15` ODS Blu-ray RLE object, `0x16` PCS, `0x17` WDS, `0x80` END)
/// into timed RGBA bitmap subtitle cues.
pub fn parse_pgs_sup_subtitles(bytes: &[u8]) -> Result<Vec<DecodedBitmapSubtitleCue>, String> {
    if bytes.len() < 13 || &bytes[0..2] != b"PG" {
        return Err("不是有效的 Blu-ray PGS (.sup) 图形字幕文件".to_string());
    }
    let mut cues: Vec<DecodedBitmapSubtitleCue> = Vec::new();
    let mut palettes: HashMap<u8, [[u8; 4]; 256]> = HashMap::new();
    let mut objects: HashMap<u16, PgsObjectBuffer> = HashMap::new();

    let mut canvas_w: u32 = 1920;
    let mut canvas_h: u32 = 1080;
    let mut cur_pts_ms: u64 = 0;
    let mut cur_palette_id: u8 = 0;
    let mut cur_comp_objects: Vec<PgsCompositionObject> = Vec::new();
    let mut has_open_cue = false;

    let mut pos = 0_usize;
    while pos + 13 <= bytes.len() {
        if &bytes[pos..pos + 2] != b"PG" {
            // Resync to next "PG" marker if padded
            if let Some(rel) = bytes[pos + 1..].windows(2).position(|w| w == b"PG") {
                pos += 1 + rel;
                continue;
            }
            break;
        }
        let pts_90k = u32::from_be_bytes([
            bytes[pos + 2],
            bytes[pos + 3],
            bytes[pos + 4],
            bytes[pos + 5],
        ]);
        let _dts_90k = u32::from_be_bytes([
            bytes[pos + 6],
            bytes[pos + 7],
            bytes[pos + 8],
            bytes[pos + 9],
        ]);
        let seg_type = bytes[pos + 10];
        let seg_len = u16::from_be_bytes([bytes[pos + 11], bytes[pos + 12]]) as usize;
        pos += 13;
        if pos + seg_len > bytes.len() {
            break;
        }
        let payload = &bytes[pos..pos + seg_len];
        pos += seg_len;
        let pts_ms = (u64::from(pts_90k).saturating_mul(1000)) / 90_000;

        match seg_type {
            0x16 => {
                // PCS (Presentation Composition Segment)
                if payload.len() >= 11 {
                    let vw = u16::from_be_bytes([payload[0], payload[1]]);
                    let vh = u16::from_be_bytes([payload[2], payload[3]]);
                    if vw > 0 && vh > 0 {
                        canvas_w = u32::from(vw);
                        canvas_h = u32::from(vh);
                    }
                    let comp_state = payload[7];
                    if comp_state == 0x80 {
                        // Epoch start resets cached objects & palettes
                        objects.clear();
                    }
                    cur_palette_id = payload[9];
                    let num_objs = usize::from(payload[10]);
                    cur_pts_ms = pts_ms;
                    cur_comp_objects.clear();
                    let mut op = 11_usize;
                    for _ in 0..num_objs {
                        if op + 8 > payload.len() {
                            break;
                        }
                        let obj_id = u16::from_be_bytes([payload[op], payload[op + 1]]);
                        let cropped = payload[op + 3];
                        let ox = u16::from_be_bytes([payload[op + 4], payload[op + 5]]);
                        let oy = u16::from_be_bytes([payload[op + 6], payload[op + 7]]);
                        op += 8;
                        if (cropped & 0x80) != 0 {
                            op = op.saturating_add(8);
                        }
                        cur_comp_objects.push(PgsCompositionObject {
                            object_id: obj_id,
                            x: ox,
                            y: oy,
                        });
                    }
                }
            }
            0x17 => {
                // WDS (Window Definition Segment) — validated and accepted
            }
            0x14 => {
                // PDS (Palette Definition Segment)
                if payload.len() >= 2 {
                    let pid = payload[0];
                    let pal = palettes.entry(pid).or_insert([[0, 0, 0, 0]; 256]);
                    for entry in payload[2..].chunks(5) {
                        if entry.len() < 5 {
                            break;
                        }
                        pal[usize::from(entry[0])] =
                            pgs_ycbcra_to_rgba(entry[1], entry[2], entry[3], entry[4]);
                    }
                }
            }
            0x15 => {
                // ODS (Object Definition Segment)
                if payload.len() >= 4 {
                    let obj_id = u16::from_be_bytes([payload[0], payload[1]]);
                    let seq_flag = payload[3];
                    let is_first = (seq_flag & 0x80) != 0;
                    if is_first {
                        if payload.len() >= 11 {
                            let w = u16::from_be_bytes([payload[7], payload[8]]);
                            let h = u16::from_be_bytes([payload[9], payload[10]]);
                            objects.insert(
                                obj_id,
                                PgsObjectBuffer {
                                    width: w,
                                    height: h,
                                    rle_data: payload[11..].to_vec(),
                                },
                            );
                        }
                    } else if let Some(existing) = objects.get_mut(&obj_id) {
                        existing.rle_data.extend_from_slice(&payload[4..]);
                    }
                }
            }
            0x80 => {
                // END of Display Set
                if has_open_cue {
                    if let Some(prev) = cues.last_mut() {
                        prev.end_ms = cur_pts_ms.max(prev.start_ms.saturating_add(200));
                    }
                    has_open_cue = false;
                }
                if !cur_comp_objects.is_empty() && cues.len() < MAX_BITMAP_SUBTITLE_CUES {
                    let pal = palettes
                        .get(&cur_palette_id)
                        .copied()
                        .unwrap_or([[0, 0, 0, 0]; 256]);
                    // Compute union bounding box of all active objects in this display set
                    let mut min_x = u32::MAX;
                    let mut min_y = u32::MAX;
                    let mut max_x = 0_u32;
                    let mut max_y = 0_u32;
                    let mut valid_objs: Vec<(u32, u32, u32, u32, Vec<u8>)> = Vec::new();
                    for comp in &cur_comp_objects {
                        if let Some(obj) = objects.get(&comp.object_id) {
                            let w = usize::from(obj.width);
                            let h = usize::from(obj.height);
                            if w == 0 || h == 0 || w > MAX_PGS_DIM || h > MAX_PGS_DIM {
                                continue;
                            }
                            let decoded = decode_pgs_rle(&obj.rle_data, w, h, &pal);
                            let ox = u32::from(comp.x);
                            let oy = u32::from(comp.y);
                            min_x = min_x.min(ox);
                            min_y = min_y.min(oy);
                            max_x = max_x.max(ox.saturating_add(w as u32));
                            max_y = max_y.max(oy.saturating_add(h as u32));
                            valid_objs.push((ox, oy, w as u32, h as u32, decoded));
                        }
                    }
                    if !valid_objs.is_empty() && max_x > min_x && max_y > min_y {
                        let box_w = (max_x - min_x).min(MAX_PGS_DIM as u32) as usize;
                        let box_h = (max_y - min_y).min(MAX_PGS_DIM as u32) as usize;
                        let mut merged = vec![0_u8; box_w * box_h * 4];
                        let mut any_visible = false;
                        for (ox, oy, ow, oh, pix) in valid_objs {
                            let rel_x = (ox - min_x) as usize;
                            let rel_y = (oy - min_y) as usize;
                            for row in 0..(oh as usize) {
                                if rel_y + row >= box_h {
                                    break;
                                }
                                for col in 0..(ow as usize) {
                                    if rel_x + col >= box_w {
                                        break;
                                    }
                                    let s_off = (row * (ow as usize) + col) * 4;
                                    let alpha = pix[s_off + 3];
                                    if alpha > 0 {
                                        any_visible = true;
                                        let d_off = ((rel_y + row) * box_w + (rel_x + col)) * 4;
                                        merged[d_off..d_off + 4]
                                            .copy_from_slice(&pix[s_off..s_off + 4]);
                                    }
                                }
                            }
                        }
                        if any_visible {
                            let cue_idx = cues.len() + 1;
                            cues.push(DecodedBitmapSubtitleCue {
                                id: format!("pgs_{cue_idx}"),
                                start_ms: cur_pts_ms,
                                end_ms: cur_pts_ms.saturating_add(3000),
                                x: min_x,
                                y: min_y,
                                width: box_w as u32,
                                height: box_h as u32,
                                canvas_width: canvas_w,
                                canvas_height: canvas_h,
                                rgba: merged,
                            });
                            has_open_cue = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    Ok(cues)
}

// --- DVD VobSub (.idx + .sub) ---

fn parse_vobsub_timestamp_ms(raw: &str) -> Option<u64> {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    let h = parts[0].parse::<u64>().ok()?;
    let m = parts[1].parse::<u64>().ok()?;
    let s = parts[2].parse::<u64>().ok()?;
    let ms = parts[3].parse::<u64>().ok()?;
    Some(((h * 3600 + m * 60 + s) * 1000).saturating_add(ms))
}

fn extract_vobsub_spu_from_chunk(chunk: &[u8]) -> Vec<u8> {
    // Handle standard MPEG-PS Private Stream 1 (0x00 0x00 0x01 0xBD) packets
    if chunk.len() >= 14 && &chunk[0..4] == b"\x00\x00\x01\xBA"
        || chunk.len() >= 9 && &chunk[0..4] == b"\x00\x00\x01\xBD"
    {
        let mut spu = Vec::new();
        let mut pos = 0_usize;
        while pos + 6 <= chunk.len() {
            if &chunk[pos..pos + 3] != b"\x00\x00\x01" {
                pos += 1;
                continue;
            }
            let stream_id = chunk[pos + 3];
            if stream_id == 0xBA {
                // MPEG-2 pack header is 14 bytes (+ stuffing in byte 13 low 3 bits)
                if pos + 14 > chunk.len() {
                    break;
                }
                let stuffing = usize::from(chunk[pos + 13] & 0x07);
                pos = pos.saturating_add(14 + stuffing);
                continue;
            }
            let pes_len = u16::from_be_bytes([chunk[pos + 4], chunk[pos + 5]]) as usize;
            let pes_end = (pos + 6 + pes_len).min(chunk.len());
            if stream_id == 0xBD && pos + 9 < pes_end {
                let hdr_data_len = usize::from(chunk[pos + 8]);
                let payload_start = pos + 9 + hdr_data_len;
                // Skip 1-byte DVD substream ID (0x20..=0x3F)
                if payload_start + 1 < pes_end {
                    spu.extend_from_slice(&chunk[payload_start + 1..pes_end]);
                }
            }
            pos = pes_end.max(pos + 6);
        }
        if !spu.is_empty() {
            return spu;
        }
    }
    // Raw SPU payload fallback
    chunk.to_vec()
}

struct NibbleReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    high_nibble: bool,
}

impl<'a> NibbleReader<'a> {
    fn new(data: &'a [u8], offset: usize) -> Self {
        Self {
            data,
            byte_pos: offset,
            high_nibble: true,
        }
    }

    fn read_nibble(&mut self) -> Option<u8> {
        if self.byte_pos >= self.data.len() {
            return None;
        }
        let b = self.data[self.byte_pos];
        if self.high_nibble {
            self.high_nibble = false;
            Some((b >> 4) & 0x0F)
        } else {
            self.high_nibble = true;
            self.byte_pos += 1;
            Some(b & 0x0F)
        }
    }

    fn align_byte(&mut self) {
        if !self.high_nibble {
            self.high_nibble = true;
            self.byte_pos += 1;
        }
    }
}

fn decode_vobsub_field(
    spu: &[u8],
    offset: usize,
    width: usize,
    height: usize,
    start_row: usize,
    color_table: &[[u8; 4]; 4],
    rgba: &mut [u8],
) {
    let mut reader = NibbleReader::new(spu, offset);
    let mut y = start_row;
    while y < height {
        let mut x = 0_usize;
        while x < width {
            let Some(n0) = reader.read_nibble() else {
                return;
            };
            let code: u16 = if n0 >= 4 {
                u16::from(n0)
            } else if n0 >= 1 {
                let Some(n1) = reader.read_nibble() else {
                    return;
                };
                (u16::from(n0) << 4) | u16::from(n1)
            } else {
                let Some(n1) = reader.read_nibble() else {
                    return;
                };
                if n1 >= 4 {
                    let Some(n2) = reader.read_nibble() else {
                        return;
                    };
                    (u16::from(n1) << 4) | u16::from(n2)
                } else {
                    let Some(n2) = reader.read_nibble() else {
                        return;
                    };
                    let Some(n3) = reader.read_nibble() else {
                        return;
                    };
                    (u16::from(n1) << 8) | (u16::from(n2) << 4) | u16::from(n3)
                }
            };
            let color_idx = usize::from(code & 0x03);
            let run_raw = usize::from(code >> 2);
            let run_len = if run_raw == 0 {
                width - x
            } else {
                run_raw.min(width - x)
            };
            let px = color_table[color_idx];
            for _ in 0..run_len {
                let off = (y * width + x) * 4;
                if off + 4 <= rgba.len() {
                    rgba[off..off + 4].copy_from_slice(&px);
                }
                x += 1;
            }
        }
        reader.align_byte();
        y += 2;
    }
}

/// Parses DVD VobSub `.idx` index text + `.sub` binary subpicture data into timed RGBA bitmap cues.
pub fn parse_vobsub_subtitles(
    idx_text: &str,
    sub_bytes: &[u8],
) -> Result<Vec<DecodedBitmapSubtitleCue>, String> {
    let mut canvas_w: u32 = 720;
    let mut canvas_h: u32 = 480;
    let mut palette_16: [[u8; 3]; 16] = [[255, 255, 255]; 16];
    let mut entries: Vec<(u64, usize)> = Vec::new();

    for raw_line in idx_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("size:") {
            if let Some((ws, hs)) = rest.trim().split_once('x') {
                if let (Ok(w), Ok(h)) = (ws.trim().parse::<u32>(), hs.trim().parse::<u32>()) {
                    if w > 0 && h > 0 {
                        canvas_w = w;
                        canvas_h = h;
                    }
                }
            }
        } else if let Some(rest) = line.strip_prefix("palette:") {
            for (idx, hex_s) in rest.split(',').take(16).enumerate() {
                let clean = hex_s.trim().trim_start_matches('#');
                if clean.len() == 6 {
                    if let Ok(rgb) = u32::from_str_radix(clean, 16) {
                        palette_16[idx] = [
                            ((rgb >> 16) & 0xFF) as u8,
                            ((rgb >> 8) & 0xFF) as u8,
                            (rgb & 0xFF) as u8,
                        ];
                    }
                }
            }
        } else if let Some(rest) = line.strip_prefix("timestamp:") {
            if let Some((ts_part, fp_part)) = rest.split_once(',') {
                if let Some(start_ms) = parse_vobsub_timestamp_ms(ts_part) {
                    if let Some(hex_fp) = fp_part.trim().strip_prefix("filepos:") {
                        if let Ok(fp) = usize::from_str_radix(hex_fp.trim(), 16) {
                            entries.push((start_ms, fp));
                        }
                    }
                }
            }
        }
    }

    if entries.is_empty() {
        return Err("VobSub .idx 文件中未找到有效的字幕时间戳条目".to_string());
    }

    let mut cues: Vec<DecodedBitmapSubtitleCue> = Vec::new();
    for (idx, &(start_ms, filepos)) in entries.iter().take(MAX_BITMAP_SUBTITLE_CUES).enumerate() {
        if filepos >= sub_bytes.len() {
            continue;
        }
        let next_pos = entries
            .get(idx + 1)
            .map_or(sub_bytes.len(), |&(_, p)| p.min(sub_bytes.len()));
        let end_slice = if next_pos > filepos {
            next_pos
        } else {
            sub_bytes.len()
        };
        let spu = extract_vobsub_spu_from_chunk(&sub_bytes[filepos..end_slice]);
        if spu.len() < 8 {
            continue;
        }
        let spu_size = (u16::from_be_bytes([spu[0], spu[1]]) as usize).min(spu.len());
        let ctrl_off = u16::from_be_bytes([spu[2], spu[3]]) as usize;
        if ctrl_off + 4 > spu_size {
            continue;
        }

        let mut color_idx = [0_usize, 1, 2, 3];
        let mut alpha_4 = [0_u8, 255, 255, 255];
        let mut x1 = 0_u32;
        let mut x2 = 0_u32;
        let mut y1 = 0_u32;
        let mut y2 = 0_u32;
        let mut even_off = 4_usize;
        let mut odd_off = 4_usize;
        let mut stop_delay_ms = 3000_u64;

        let mut seq_pos = ctrl_off;
        for _ in 0..16 {
            if seq_pos + 4 > spu_size {
                break;
            }
            let delay_ticks = u16::from_be_bytes([spu[seq_pos], spu[seq_pos + 1]]);
            let next_seq = u16::from_be_bytes([spu[seq_pos + 2], spu[seq_pos + 3]]) as usize;
            let mut cmd_pos = seq_pos + 4;
            while cmd_pos < spu_size {
                let cmd = spu[cmd_pos];
                cmd_pos += 1;
                match cmd {
                    0x00 | 0x01 => {}
                    0x02 => {
                        let d_ms = (u64::from(delay_ticks).saturating_mul(1024)) / 90;
                        if d_ms > 100 {
                            stop_delay_ms = d_ms;
                        }
                    }
                    0x03 if cmd_pos + 2 <= spu_size => {
                        let b0 = spu[cmd_pos];
                        let b1 = spu[cmd_pos + 1];
                        color_idx = [
                            usize::from(b1 & 0x0F),
                            usize::from((b1 >> 4) & 0x0F),
                            usize::from(b0 & 0x0F),
                            usize::from((b0 >> 4) & 0x0F),
                        ];
                        cmd_pos += 2;
                    }
                    0x04 if cmd_pos + 2 <= spu_size => {
                        let b0 = spu[cmd_pos];
                        let b1 = spu[cmd_pos + 1];
                        alpha_4 = [
                            (b1 & 0x0F).saturating_mul(17),
                            ((b1 >> 4) & 0x0F).saturating_mul(17),
                            (b0 & 0x0F).saturating_mul(17),
                            ((b0 >> 4) & 0x0F).saturating_mul(17),
                        ];
                        cmd_pos += 2;
                    }
                    0x05 if cmd_pos + 6 <= spu_size => {
                        let c = &spu[cmd_pos..cmd_pos + 6];
                        x1 = (u32::from(c[0]) << 4) | (u32::from(c[1]) >> 4);
                        x2 = ((u32::from(c[1] & 0x0F)) << 8) | u32::from(c[2]);
                        y1 = (u32::from(c[3]) << 4) | (u32::from(c[4]) >> 4);
                        y2 = ((u32::from(c[4] & 0x0F)) << 8) | u32::from(c[5]);
                        cmd_pos += 6;
                    }
                    0x06 if cmd_pos + 4 <= spu_size => {
                        even_off = u16::from_be_bytes([spu[cmd_pos], spu[cmd_pos + 1]]) as usize;
                        odd_off = u16::from_be_bytes([spu[cmd_pos + 2], spu[cmd_pos + 3]]) as usize;
                        cmd_pos += 4;
                    }
                    0xFF => break,
                    _ => break,
                }
            }
            if next_seq <= seq_pos || next_seq >= spu_size {
                break;
            }
            seq_pos = next_seq;
        }

        if x2 < x1 || y2 < y1 {
            continue;
        }
        let w = (x2 - x1 + 1).min(MAX_PGS_DIM as u32) as usize;
        let h = (y2 - y1 + 1).min(MAX_PGS_DIM as u32) as usize;
        if w == 0 || h == 0 {
            continue;
        }

        let mut color_table = [[0_u8; 4]; 4];
        for (slot, (&cidx, &alpha)) in color_table
            .iter_mut()
            .zip(color_idx.iter().zip(alpha_4.iter()))
        {
            let rgb = palette_16[cidx & 0x0F];
            *slot = [rgb[0], rgb[1], rgb[2], alpha];
        }
        let mut rgba = vec![0_u8; w * h * 4];
        decode_vobsub_field(&spu[..spu_size], even_off, w, h, 0, &color_table, &mut rgba);
        decode_vobsub_field(&spu[..spu_size], odd_off, w, h, 1, &color_table, &mut rgba);

        let has_alpha = rgba.chunks(4).any(|px| px.len() == 4 && px[3] > 0);
        if !has_alpha {
            continue;
        }
        cues.push(DecodedBitmapSubtitleCue {
            id: format!("vob_{}", cues.len() + 1),
            start_ms,
            end_ms: start_ms.saturating_add(stop_delay_ms),
            x: x1,
            y: y1,
            width: w as u32,
            height: h as u32,
            canvas_width: canvas_w,
            canvas_height: canvas_h,
            rgba,
        });
    }

    Ok(cues)
}

/// Encodes decoded PGS/VobSub bitmap subtitle cues into PNG Base64 payloads for canvas overlay.
pub fn encode_bitmap_cues_to_payload(
    cues: &[DecodedBitmapSubtitleCue],
) -> Result<Vec<BitmapSubtitleCuePayload>, String> {
    let mut out = Vec::with_capacity(cues.len());
    for cue in cues {
        let frame = RgbaFrame::new(cue.width, cue.height, cue.rgba.clone())
            .map_err(|e| format!("图形字幕帧无效: {e}"))?;
        let png = encode_rgba_png_fast(&frame).map_err(|e| format!("编码图形字幕 PNG 失败: {e}"))?;
        out.push(BitmapSubtitleCuePayload {
            id: cue.id.clone(),
            start_ms: cue.start_ms,
            end_ms: cue.end_ms,
            x: cue.x,
            y: cue.y,
            width: cue.width,
            height: cue.height,
            canvas_width: cue.canvas_width,
            canvas_height: cue.canvas_height,
            png_base64: encode_base64_std(&png),
        });
    }
    Ok(out)
}

/// Composites a transparent bitmap subtitle cue onto a padded high-contrast white canvas with
/// dark glyphs (upscaled 2x if tiny) so offline OCR engines achieve maximum subtitle accuracy.
pub fn composite_bitmap_cue_for_ocr(cue: &DecodedBitmapSubtitleCue) -> Result<RgbaFrame, String> {
    let sw = cue.width as usize;
    let sh = cue.height as usize;
    if sw == 0 || sh == 0 || cue.rgba.len() != sw * sh * 4 {
        return Err("图形字幕像素尺寸无效".to_string());
    }
    // Estimate average luma of visible foreground pixels (subtitles are usually bright white/yellow)
    let mut luma_sum = 0_u64;
    let mut vis_count = 0_u64;
    for px in cue.rgba.chunks(4) {
        if px.len() == 4 && px[3] >= 48 {
            let luma = (u64::from(px[0]) * 299 + u64::from(px[1]) * 587 + u64::from(px[2]) * 114)
                / 1000;
            luma_sum += luma;
            vis_count += 1;
        }
    }
    let bright_fg = vis_count > 0 && (luma_sum / vis_count) >= 120;
    let scale: usize = if sh < 48 { 2 } else { 1 };
    let pad: usize = 20;
    let out_w = sw * scale + pad * 2;
    let out_h = sh * scale + pad * 2;
    let mut out = vec![255_u8; out_w * out_h * 4]; // crisp white background

    for y in 0..sh {
        for x in 0..sw {
            let s_off = (y * sw + x) * 4;
            let a = f32::from(cue.rgba[s_off + 3]) / 255.0;
            if a <= 0.05 {
                continue;
            }
            let r = f32::from(cue.rgba[s_off]);
            let g = f32::from(cue.rgba[s_off + 1]);
            let b = f32::from(cue.rgba[s_off + 2]);
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            // Convert bright subtitle text with dark outline into crisp dark-on-white glyphs
            let ink = if bright_fg {
                if luma >= 128.0 {
                    (255.0 - luma).clamp(0.0, 90.0)
                } else {
                    245.0
                }
            } else {
                luma.clamp(0.0, 255.0)
            };
            let blended = (ink * a + 255.0 * (1.0 - a)).clamp(0.0, 255.0).round() as u8;
            for sy in 0..scale {
                for sx in 0..scale {
                    let dx = pad + x * scale + sx;
                    let dy = pad + y * scale + sy;
                    let d_off = (dy * out_w + dx) * 4;
                    out[d_off] = blended;
                    out[d_off + 1] = blended;
                    out[d_off + 2] = blended;
                    out[d_off + 3] = 255;
                }
            }
        }
    }

    RgbaFrame::new(out_w as u32, out_h as u32, out).map_err(|e| format!("构造 OCR 图像帧失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_stereo_wav(sr: u32, left: &[i16], right: &[i16]) -> Vec<u8> {
        let frames = left.len().min(right.len());
        let data_bytes = (frames * 4) as u32;
        let riff_size = data_bytes + 36;
        let mut out = Vec::with_capacity(44 + frames * 4);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16_u32.to_le_bytes());
        out.extend_from_slice(&1_u16.to_le_bytes());
        out.extend_from_slice(&2_u16.to_le_bytes());
        out.extend_from_slice(&sr.to_le_bytes());
        out.extend_from_slice(&(sr * 4).to_le_bytes());
        out.extend_from_slice(&4_u16.to_le_bytes());
        out.extend_from_slice(&16_u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for (&l, &r) in left.iter().zip(right.iter()).take(frames) {
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
        out
    }

    #[test]
    fn vocal_isolation_keeps_center_vocal_and_suppresses_out_of_phase_side() {
        let sr = 16_000_u32;
        let n = 8_000_usize;
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        for i in 0..n {
            let t = (i as f64) / f64::from(sr);
            let vocal = (2.0 * PI * 1200.0 * t).sin() * 0.45;
            let wide_bgm = (2.0 * PI * 400.0 * t).sin() * 0.40;
            left.push(((vocal + wide_bgm) * 32000.0) as i16);
            right.push(((vocal - wide_bgm) * 32000.0) as i16);
        }
        let wav = build_stereo_wav(sr, &left, &right);
        let (iso_wav, report) = isolate_vocals_pcm16_wav(&wav).expect("isolate vocals");
        assert_eq!(report.sample_rate, sr);
        assert_eq!(report.input_channels, 2);
        assert_eq!(report.output_channels, 1);
        assert_eq!(report.frame_count, n);
        assert!(iso_wav.len() > 44);
        assert!(report.vocal_presence_ratio > 0.35);
    }

    #[test]
    fn mp3_flac_m4a_metadata_and_lyrics_roundtrip() {
        let merged = AudioMetadataAndLyrics {
            file_path: String::new(),
            format: "mp3".to_string(),
            title: "夜曲".to_string(),
            artist: "测试歌手".to_string(),
            album: "十一月的萧邦".to_string(),
            lyrics: "[00:01.20]一群嗜血的蚂蚁\n[00:04.50]被腐肉所吸引".to_string(),
            has_synced_lyrics: true,
            cover_mime: "image/png".to_string(),
            cover_base64: String::new(),
            editable: true,
        };
        let fake_png = b"\x89PNG\r\n\x1a\n12345678";

        // MP3 ID3v2 round-trip
        let mp3_out = write_mp3_id3v2_bytes(&[0xFF, 0xFB, 0x90, 0x00], &merged, Some(fake_png));
        let mp3_read = read_mp3_id3v2_bytes(&mp3_out);
        assert_eq!(mp3_read.title, "夜曲");
        assert_eq!(mp3_read.artist, "测试歌手");
        assert_eq!(mp3_read.album, "十一月的萧邦");
        assert!(mp3_read.has_synced_lyrics);
        assert_eq!(mp3_read.cover_mime, "image/png");

        // FLAC round-trip
        let mut min_flac = b"fLaC".to_vec();
        min_flac.push(0x80); // last block, STREAMINFO (0)
        min_flac.extend_from_slice(&[0, 0, 4]);
        min_flac.extend_from_slice(&[1, 2, 3, 4]);
        min_flac.extend_from_slice(&[0xFF, 0xF8, 0x00, 0x00]); // audio tail
        let flac_out = write_flac_metadata_bytes(&min_flac, &merged, Some(fake_png)).expect("flac");
        let flac_read = read_flac_metadata_bytes(&flac_out);
        assert_eq!(flac_read.title, "夜曲");
        assert_eq!(flac_read.artist, "测试歌手");
        assert!(flac_read.has_synced_lyrics);
        assert_eq!(flac_read.cover_mime, "image/png");

        // M4A round-trip
        let ftyp = wrap_mp4_box(b"ftyp", b"M4A \x00\x00\x00\x00M4A ");
        let mvhd = wrap_mp4_box(b"mvhd", &[0_u8; 16]);
        let moov = wrap_mp4_box(b"moov", &mvhd);
        let mdat = wrap_mp4_box(b"mdat", &[1, 2, 3, 4]);
        let mut min_m4a = Vec::new();
        min_m4a.extend_from_slice(&ftyp);
        min_m4a.extend_from_slice(&moov);
        min_m4a.extend_from_slice(&mdat);
        let m4a_out = write_m4a_metadata_bytes(&min_m4a, &merged, Some(fake_png)).expect("m4a");
        let m4a_read = read_m4a_metadata_bytes(&m4a_out);
        assert_eq!(m4a_read.title, "夜曲");
        assert_eq!(m4a_read.artist, "测试歌手");
        assert_eq!(m4a_read.album, "十一月的萧邦");
        assert!(m4a_read.has_synced_lyrics);
        assert_eq!(m4a_read.cover_mime, "image/png");
    }

    #[test]
    fn pgs_sup_decoder_extracts_timed_rgba_cue() {
        let mut sup = Vec::new();
        let push_seg = |dst: &mut Vec<u8>, pts_ms: u64, seg_type: u8, body: &[u8]| {
            let pts_90k = ((pts_ms * 90) as u32).to_be_bytes();
            dst.extend_from_slice(b"PG");
            dst.extend_from_slice(&pts_90k);
            dst.extend_from_slice(&0_u32.to_be_bytes());
            dst.push(seg_type);
            dst.extend_from_slice(&(body.len() as u16).to_be_bytes());
            dst.extend_from_slice(body);
        };

        // PCS at 1000ms: 1920x1080, 1 object id=1 at (100, 900)
        let mut pcs = Vec::new();
        pcs.extend_from_slice(&1920_u16.to_be_bytes());
        pcs.extend_from_slice(&1080_u16.to_be_bytes());
        pcs.push(0x10);
        pcs.extend_from_slice(&1_u16.to_be_bytes());
        pcs.push(0x80); // epoch start
        pcs.push(0);
        pcs.push(0); // palette id 0
        pcs.push(1); // 1 object
        pcs.extend_from_slice(&1_u16.to_be_bytes()); // obj id
        pcs.push(0); // window id
        pcs.push(0); // not cropped
        pcs.extend_from_slice(&100_u16.to_be_bytes());
        pcs.extend_from_slice(&900_u16.to_be_bytes());
        push_seg(&mut sup, 1000, 0x16, &pcs);

        // PDS: palette 0, entry 1 = bright white opaque
        let pds = vec![0, 0, 1, 235, 128, 128, 255];
        push_seg(&mut sup, 1000, 0x14, &pds);

        // ODS: object 1, 4x2 solid color 1
        let mut ods = Vec::new();
        ods.extend_from_slice(&1_u16.to_be_bytes());
        ods.push(0);
        ods.push(0xC0); // first & last
        ods.extend_from_slice(&[0, 0, 14]);
        ods.extend_from_slice(&4_u16.to_be_bytes());
        ods.extend_from_slice(&2_u16.to_be_bytes());
        ods.extend_from_slice(&[1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 0]);
        push_seg(&mut sup, 1000, 0x15, &ods);
        push_seg(&mut sup, 1000, 0x80, &[]);

        // Clear display set at 3500ms
        let mut pcs_clear = Vec::new();
        pcs_clear.extend_from_slice(&1920_u16.to_be_bytes());
        pcs_clear.extend_from_slice(&1080_u16.to_be_bytes());
        pcs_clear.push(0x10);
        pcs_clear.extend_from_slice(&2_u16.to_be_bytes());
        pcs_clear.push(0x00);
        pcs_clear.push(0);
        pcs_clear.push(0);
        pcs_clear.push(0); // 0 objects => clear
        push_seg(&mut sup, 3500, 0x16, &pcs_clear);
        push_seg(&mut sup, 3500, 0x80, &[]);

        let cues = parse_pgs_sup_subtitles(&sup).expect("parse pgs");
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].start_ms, 1000);
        assert_eq!(cues[0].end_ms, 3500);
        assert_eq!(cues[0].width, 4);
        assert_eq!(cues[0].height, 2);
        assert_eq!(cues[0].rgba[3], 255);
    }
}
