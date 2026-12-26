//! Archive direct photo/comic streaming reader (`.zip`, `.cbz`, `.7z`, `.rar`, `.cbr`),
//! multi-photo animated GIF synthesizer, 4/6/9-grid social slicer, 6 magazine collage templates,
//! PSD 8/16-bit raw & PackBits RLE per-layer visibility compositor & single-layer PNG exporter,
//! OpenEXR scanline HDR tone-mapped decoder, CorelDRAW `.cdr` preview extractor, and long-tail
//! format universal decoder.

use crate::common::{
    apply_exif_orientation, crop_rgba, detect_photo_format_label, draw_bitmap_text_line,
    draw_filled_rect_rgba, encode_photo_bytes, encode_rgba_png_fast, read_exif_orientation,
    resize_rgba_bilinear_platform, DecodedPhotoFrame, PlatformError, PlatformResult, RgbaFrame,
};
use crate::photo_exif::natural_cmp_str;
use crate::photo_pro::{
    convert_wide_gamut_to_srgb_rgba, decode_bayer_cfa_tiff_rgba, decode_dwg_bmp_or_dib_internal,
    decode_dwg_preview_bytes_rgba, extract_eps_or_ai_preview_bytes, inspect_icc_color_profile,
    linear_to_srgb_u8_internal, render_dxf_str_preview_rgba, PsdLayerInfo,
};
use image::ImageFormat;
use pinshot_core::{encode_gif89a, parse_hex_color_rgb, PhotoExportFormat, RectArea};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufReader, Cursor, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_ARCHIVE_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024; // 2 GB archive container cap
const MAX_ARCHIVE_ENTRY_BYTES: u64 = 64 * 1024 * 1024; // 64 MB single image entry cap
const MAX_PRO_LONGTAIL_BYTES: u64 = 128 * 1024 * 1024;

pub const SUPPORTED_PHOTO_ARCHIVE_EXTENSIONS: &[&str] = &[
    "zip", "cbz", "7z", "rar", "cbr", "epub", "tar", "tgz", "gz", "zst", "tzst",
];

const ARCHIVE_INNER_IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "jpe", "jfif", "webp", "bmp", "dib", "gif", "tif", "tiff", "ico",
    "heic", "heif", "hif", "avif", "jxl", "tga", "pnm", "ppm", "pgm", "pbm", "pam", "qoi", "dds",
    "hdr", "psd", "psb", "exr", "cdr", "dng", "cr2", "cr3", "nef", "arw", "raf", "svg",
];

fn encode_base64_std(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0usize;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

/// Checks whether a local file path has a supported comic/photo/ebook/tarball archive extension
/// (`.zip`, `.cbz`, `.7z`, `.rar`, `.cbr`, `.epub`, `.tar`, `.tar.gz`, `.tgz`, `.tar.zst`, `.tzst`).
pub fn is_supported_photo_archive_path(path: &Path) -> bool {
    let Some(name_lower) = path.file_name().and_then(|n| n.to_str()).map(str::to_ascii_lowercase)
    else {
        return false;
    };
    if name_lower.ends_with(".tar.gz") || name_lower.ends_with(".tar.zst") {
        return true;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            let lower = ext.trim().to_ascii_lowercase();
            matches!(
                lower.as_str(),
                "zip" | "cbz" | "7z" | "rar" | "cbr" | "epub" | "tar" | "tgz" | "tzst"
            )
        })
}

// =============================================================================
// 1. Archive Direct Photo / Comic Streaming Reader (.zip, .cbz, .7z, .rar, .cbr)
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArchivePhotoEntry {
    pub index: usize,
    pub entry_path: String,
    pub display_path: String,
    pub folder_path: String,
    pub file_name: String,
    pub format_label: String,
    pub compressed_bytes: u64,
    pub uncompressed_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveInspectResult {
    pub archive_path: String,
    pub archive_name: String,
    pub archive_format: String,
    pub total_images: usize,
    pub folders: Vec<String>,
    pub entries: Vec<ArchivePhotoEntry>,
}

#[derive(Debug, Clone)]
pub struct ArchiveDecodedEntry {
    pub archive_path: String,
    pub entry_path: String,
    pub file_name: String,
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    pub data_url: String,
    pub frame: RgbaFrame,
}

fn validate_safe_archive_entry_name(raw: &str) -> Option<(String, String, String, String)> {
    if raw.is_empty() || raw.len() > 1024 {
        return None;
    }
    if raw.starts_with('-') || raw.bytes().any(|b| b == 0 || (b < 0x20 && b != b'\t')) {
        return None;
    }
    let normalized = raw.replace('\\', "/");
    if normalized.ends_with('/') {
        return None;
    }
    let trimmed = normalized.trim_start_matches("./").trim_start_matches('/');
    if trimmed.is_empty() {
        return None;
    }

    let mut parts: Vec<&str> = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.eq_ignore_ascii_case("__MACOSX") {
            return None;
        }
        parts.push(seg);
    }
    let &file_name = parts.last()?;
    if file_name.starts_with('.')
        || file_name.starts_with("._")
        || file_name.eq_ignore_ascii_case("Thumbs.db")
        || file_name.eq_ignore_ascii_case("desktop.ini")
    {
        return None;
    }

    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)?;
    if !ARCHIVE_INNER_IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return None;
    }

    let folder_path = if parts.len() > 1 {
        parts[..parts.len() - 1].join("/")
    } else {
        String::new()
    };
    let display_path = parts.join("/");
    Some((
        display_path,
        folder_path,
        file_name.to_string(),
        ext.to_ascii_uppercase(),
    ))
}

fn is_pkzip_magic(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    if f.read_exact(&mut magic).is_err() {
        return false;
    }
    matches!(&magic, b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08")
}

fn sort_and_finalize_archive_entries(
    archive_path: &Path,
    archive_format: String,
    mut entries: Vec<ArchivePhotoEntry>,
) -> ArchiveInspectResult {
    entries.sort_by(|a, b| {
        natural_cmp_str(&a.folder_path, &b.folder_path)
            .then_with(|| natural_cmp_str(&a.file_name, &b.file_name))
    });
    let mut folder_set = BTreeSet::new();
    for (idx, item) in entries.iter_mut().enumerate() {
        item.index = idx;
        if !item.folder_path.is_empty() {
            folder_set.insert(item.folder_path.clone());
        }
    }
    let mut folders: Vec<String> = folder_set.into_iter().collect();
    folders.sort_by(|a, b| natural_cmp_str(a, b));

    let archive_name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archive")
        .to_string();
    let total_images = entries.len();
    ArchiveInspectResult {
        archive_path: archive_path.to_string_lossy().into_owned(),
        archive_name,
        archive_format,
        total_images,
        folders,
        entries,
    }
}

fn inspect_zip_archive_entries(
    archive_path: &Path,
    format_label: String,
) -> PlatformResult<ArchiveInspectResult> {
    let file = fs::File::open(archive_path)
        .map_err(|e| PlatformError::Storage(format!("无法打开压缩包文件: {e}")))?;
    let mut archive = zip::ZipArchive::new(BufReader::new(file))
        .map_err(|e| PlatformError::Image(format!("解析压缩包目录结构失败: {e}")))?;

    let cap = archive.len().min(20_000);
    let mut entries = Vec::new();
    for i in 0..cap {
        let Ok(zf) = archive.by_index(i) else {
            continue;
        };
        if zf.is_dir() {
            continue;
        }
        let raw_name = zf.name().to_string();
        let Some((display_path, folder_path, file_name, fmt)) =
            validate_safe_archive_entry_name(&raw_name)
        else {
            continue;
        };
        entries.push(ArchivePhotoEntry {
            index: 0,
            entry_path: raw_name,
            display_path,
            folder_path,
            file_name,
            format_label: fmt,
            compressed_bytes: zf.compressed_size(),
            uncompressed_bytes: zf.size(),
        });
    }
    Ok(sort_and_finalize_archive_entries(
        archive_path,
        format_label,
        entries,
    ))
}

fn resolve_os_tar_executable() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(sys_root) = std::env::var_os("SystemRoot") {
            let candidate = PathBuf::from(sys_root).join("System32").join("tar.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
        PathBuf::from("tar.exe")
    }
    #[cfg(target_os = "macos")]
    {
        let bsdtar = PathBuf::from("/usr/bin/bsdtar");
        if bsdtar.is_file() {
            return bsdtar;
        }
        PathBuf::from("/usr/bin/tar")
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        for candidate in ["/usr/bin/bsdtar", "/bin/bsdtar", "/usr/bin/tar", "/bin/tar"] {
            let pb = PathBuf::from(candidate);
            if pb.is_file() {
                return pb;
            }
        }
        PathBuf::from("tar")
    }
}

fn apply_headless_command_flags(cmd: &mut Command) {
    cmd.stdin(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn safe_archive_cli_arg(archive_path: &Path) -> PlatformResult<PathBuf> {
    let canonical = fs::canonicalize(archive_path).unwrap_or_else(|_| archive_path.to_path_buf());
    #[cfg(target_os = "windows")]
    let canonical = {
        let raw = canonical.to_string_lossy();
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            PathBuf::from(stripped)
        } else {
            canonical
        }
    };
    let s = canonical.to_string_lossy();
    if s.is_empty() || s.starts_with('-') || s.contains('\0') {
        return Err(PlatformError::Storage("压缩包文件路径不合法".to_string()));
    }
    Ok(canonical)
}

fn escape_tar_glob_pattern(entry_path: &str) -> String {
    let mut out = String::with_capacity(entry_path.len() + 8);
    for ch in entry_path.chars() {
        if matches!(ch, '[' | ']' | '*' | '?' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn inspect_archive_via_os_tar(
    archive_path: &Path,
    format_label: String,
) -> PlatformResult<ArchiveInspectResult> {
    let safe_arc = safe_archive_cli_arg(archive_path)?;
    let tar_bin = resolve_os_tar_executable();
    let mut cmd = Command::new(&tar_bin);
    apply_headless_command_flags(&mut cmd);
    cmd.arg("-tf").arg(&safe_arc);
    let output = cmd.output().map_err(|e| {
        PlatformError::Storage(format!("调用系统压缩流读取器失败: {e}"))
    })?;
    if !output.status.success() && output.stdout.is_empty() {
        let stderr_hint = String::from_utf8_lossy(&output.stderr);
        let detail = stderr_hint.lines().next().unwrap_or("格式不受当前系统支持");
        return Err(PlatformError::Image(format!(
            "无法直接读取 {format_label} 压缩包目录（{detail}）"
        )));
    }

    let listing = String::from_utf8_lossy(&output.stdout);
    let mut entries = Vec::new();
    for raw_line in listing.lines().take(20_000) {
        let cleaned = raw_line.trim_end_matches('\r');
        let Some((display_path, folder_path, file_name, fmt)) =
            validate_safe_archive_entry_name(cleaned)
        else {
            continue;
        };
        entries.push(ArchivePhotoEntry {
            index: 0,
            entry_path: cleaned.to_string(),
            display_path,
            folder_path,
            file_name,
            format_label: fmt,
            compressed_bytes: 0,
            uncompressed_bytes: 0,
        });
    }
    Ok(sort_and_finalize_archive_entries(
        archive_path,
        format_label,
        entries,
    ))
}

// ---------- Pure-Rust EPUB (OPF Spine/Manifest) & TAR / TAR.GZ / TAR.ZST Direct Readers (v1.18, Item #8) ----------

fn decode_percent_uri_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(v) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|hex_str| u8::from_str_radix(hex_str, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn resolve_relative_zip_path(base_dir: &str, href: &str) -> String {
    let clean_href = href.split('#').next().unwrap_or(href).split('?').next().unwrap_or(href);
    let decoded = decode_percent_uri_path(clean_href).replace('\\', "/");
    let combined = if decoded.starts_with('/') || base_dir.is_empty() {
        decoded.trim_start_matches('/').to_string()
    } else {
        format!("{}/{decoded}", base_dir.trim_end_matches('/'))
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in combined.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            parts.pop();
        } else {
            parts.push(seg);
        }
    }
    parts.join("/")
}

fn extract_xml_attr(tag: &str, attr: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{attr}={quote}");
        if let Some(pos) = tag.find(&needle) {
            let rest = &tag[pos + needle.len()..];
            if let Some(end) = rest.find(quote) {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}

fn read_zip_text_entry_lossy(
    archive: &mut zip::ZipArchive<BufReader<fs::File>>,
    target_path: &str,
) -> Option<String> {
    let norm = target_path.replace('\\', "/");
    let mut found_idx = None;
    for i in 0..archive.len() {
        if let Ok(zf) = archive.by_index(i) {
            if zf.name() == target_path || zf.name().replace('\\', "/").eq_ignore_ascii_case(&norm)
            {
                found_idx = Some(i);
                break;
            }
        }
    }
    let idx = found_idx?;
    let zf = archive.by_index(idx).ok()?;
    let mut buf = Vec::new();
    zf.take(4 * 1024 * 1024).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn inspect_epub_archive_entries(archive_path: &Path) -> PlatformResult<ArchiveInspectResult> {
    let file = fs::File::open(archive_path)
        .map_err(|e| PlatformError::Storage(format!("无法打开 EPUB 文件: {e}")))?;
    let mut archive = zip::ZipArchive::new(BufReader::new(file))
        .map_err(|e| PlatformError::Image(format!("解析 EPUB 容器失败: {e}")))?;

    // Map normalized zip paths -> (raw_name, comp_size, uncomp_size)
    let mut all_zip_entries: std::collections::HashMap<String, (String, u64, u64)> =
        std::collections::HashMap::new();
    let cap = archive.len().min(20_000);
    for i in 0..cap {
        let Ok(zf) = archive.by_index(i) else {
            continue;
        };
        if zf.is_dir() {
            continue;
        }
        let raw = zf.name().to_string();
        let norm = raw.replace('\\', "/").trim_start_matches('/').to_string();
        all_zip_entries.insert(norm.to_ascii_lowercase(), (raw, zf.compressed_size(), zf.size()));
    }

    // 1. Locate OPF via META-INF/container.xml
    let mut opf_path: Option<String> = read_zip_text_entry_lossy(&mut archive, "META-INF/container.xml")
        .and_then(|xml| extract_xml_attr(&xml, "full-path"));
    if opf_path.is_none() {
        opf_path = all_zip_entries
            .values()
            .find(|(raw, _, _)| raw.to_ascii_lowercase().ends_with(".opf"))
            .map(|(raw, _, _)| raw.clone());
    }

    let mut ordered_image_paths: Vec<String> = Vec::new();
    let mut seen_lower: std::collections::HashSet<String> = std::collections::HashSet::new();

    if let Some(ref opf_p) = opf_path {
        if let Some(opf_xml) = read_zip_text_entry_lossy(&mut archive, opf_p) {
            let opf_norm = opf_p.replace('\\', "/");
            let opf_dir = opf_norm
                .rsplit_once('/')
                .map_or("", |(d, _)| d);

            let mut manifest_by_id: std::collections::HashMap<String, (String, String, bool)> =
                std::collections::HashMap::new();
            let mut manifest_image_order: Vec<String> = Vec::new();
            let mut cover_images: Vec<String> = Vec::new();

            // Parse <item ...> tags from <manifest>
            let mut scan = opf_xml.as_str();
            while let Some(pos) = scan.find("<item") {
                let after = &scan[pos..];
                let next_ch = after.as_bytes().get(5).copied().unwrap_or(b' ');
                if !matches!(next_ch, b' ' | b'\t' | b'\r' | b'\n') {
                    scan = &after[5..];
                    continue;
                }
                let Some(end) = after.find('>') else {
                    break;
                };
                let tag = &after[..=end];
                scan = &after[end + 1..];
                let id = extract_xml_attr(tag, "id").unwrap_or_default();
                let href = extract_xml_attr(tag, "href").unwrap_or_default();
                let media_type = extract_xml_attr(tag, "media-type")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let props = extract_xml_attr(tag, "properties")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if href.is_empty() {
                    continue;
                }
                let resolved = resolve_relative_zip_path(opf_dir, &href);
                let is_img = media_type.starts_with("image/")
                    || validate_safe_archive_entry_name(&resolved).is_some();
                let is_cover = props.contains("cover-image")
                    || id.to_ascii_lowercase().contains("cover");
                if is_img {
                    if is_cover {
                        cover_images.push(resolved.clone());
                    }
                    manifest_image_order.push(resolved.clone());
                }
                if !id.is_empty() {
                    manifest_by_id.insert(id, (resolved, media_type, is_img));
                }
            }

            // Cover images first
            for cp in cover_images {
                let low = cp.to_ascii_lowercase();
                if seen_lower.insert(low) {
                    ordered_image_paths.push(cp);
                }
            }

            // Walk <spine> <itemref idref="..."/> in exact reading order
            let mut s_scan = opf_xml.as_str();
            let mut spine_ids = Vec::new();
            while let Some(pos) = s_scan.find("<itemref") {
                let after = &s_scan[pos..];
                let Some(end) = after.find('>') else {
                    break;
                };
                let tag = &after[..=end];
                s_scan = &after[end + 1..];
                if let Some(idref) = extract_xml_attr(tag, "idref") {
                    spine_ids.push(idref);
                }
            }

            for idref in spine_ids {
                let Some((doc_path, media_type, is_img)) = manifest_by_id.get(&idref) else {
                    continue;
                };
                if *is_img {
                    let low = doc_path.to_ascii_lowercase();
                    if seen_lower.insert(low) {
                        ordered_image_paths.push(doc_path.clone());
                    }
                } else if media_type.contains("html") || media_type.contains("xml") || media_type.is_empty() {
                    if let Some(xhtml) = read_zip_text_entry_lossy(&mut archive, doc_path) {
                        let doc_dir = doc_path.rsplit_once('/').map_or("", |(d, _)| d);
                        for needle in ["src=", "xlink:href=", "href="] {
                            let mut hscan = xhtml.as_str();
                            while let Some(p) = hscan.find(needle) {
                                let rest = &hscan[p + needle.len()..];
                                let q = rest.as_bytes().first().copied().unwrap_or(0);
                                if q == b'"' || q == b'\'' {
                                    let inner = &rest[1..];
                                    if let Some(end) = inner.find(q as char) {
                                        let href_val = &inner[..end];
                                        let resolved = resolve_relative_zip_path(doc_dir, href_val);
                                        if validate_safe_archive_entry_name(&resolved).is_some() {
                                            let low = resolved.to_ascii_lowercase();
                                            if seen_lower.insert(low) {
                                                ordered_image_paths.push(resolved);
                                            }
                                        }
                                        hscan = &inner[end + 1..];
                                        continue;
                                    }
                                }
                                hscan = rest;
                            }
                        }
                    }
                }
            }

            // Append remaining manifest images not already linked in spine
            for mp in manifest_image_order {
                let low = mp.to_ascii_lowercase();
                if seen_lower.insert(low) {
                    ordered_image_paths.push(mp);
                }
            }
        }
    }

    let mut entries = Vec::new();
    let mut folder_set = BTreeSet::new();
    for resolved in ordered_image_paths {
        let key = resolved.to_ascii_lowercase();
        let Some((raw_name, comp_sz, uncomp_sz)) = all_zip_entries.get(&key) else {
            continue;
        };
        let Some((dp, fp, fname, fmt)) = validate_safe_archive_entry_name(raw_name) else {
            continue;
        };
        if !fp.is_empty() {
            folder_set.insert(fp.clone());
        }
        entries.push(ArchivePhotoEntry {
            index: entries.len(),
            entry_path: raw_name.clone(),
            display_path: dp,
            folder_path: fp,
            file_name: fname,
            format_label: fmt,
            compressed_bytes: *comp_sz,
            uncompressed_bytes: *uncomp_sz,
        });
    }

    if entries.is_empty() {
        return inspect_zip_archive_entries(archive_path, "EPUB".to_string());
    }

    let mut folders: Vec<String> = folder_set.into_iter().collect();
    folders.sort_by(|a, b| natural_cmp_str(a, b));
    let archive_name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("book.epub")
        .to_string();
    let total_images = entries.len();
    Ok(ArchiveInspectResult {
        archive_path: archive_path.to_string_lossy().into_owned(),
        archive_name,
        archive_format: "EPUB".to_string(),
        total_images,
        folders,
        entries,
    })
}

/// Decompresses an RFC 1952 GZIP stream (`1F 8B 08`) in pure Rust.
pub fn decompress_gzip_stream_v18(bytes: &[u8], max_output: usize) -> Option<Vec<u8>> {
    if bytes.len() < 18 || bytes[0] != 0x1F || bytes[1] != 0x8B || bytes[2] != 8 {
        return None;
    }
    let flg = bytes[3];
    let mut cur = 10usize;
    if (flg & 0x04) != 0 {
        let xlen = u16::from_le_bytes([*bytes.get(cur)?, *bytes.get(cur + 1)?]) as usize;
        cur = cur.checked_add(2)?.checked_add(xlen)?;
    }
    if (flg & 0x08) != 0 {
        while *bytes.get(cur)? != 0 {
            cur += 1;
        }
        cur += 1;
    }
    if (flg & 0x10) != 0 {
        while *bytes.get(cur)? != 0 {
            cur += 1;
        }
        cur += 1;
    }
    if (flg & 0x02) != 0 {
        cur = cur.checked_add(2)?;
    }
    if cur + 8 > bytes.len() {
        return None;
    }
    crate::photo_v17_pro::inflate_raw_deflate(&bytes[cur..bytes.len() - 8], max_output)
}

fn parse_tar_octal_or_base256(field: &[u8]) -> Option<u64> {
    if field.is_empty() {
        return Some(0);
    }
    if (field[0] & 0x80) != 0 {
        let mut v = u64::from(field[0] & 0x7F);
        for &b in &field[1..] {
            v = (v << 8) | u64::from(b);
        }
        return Some(v);
    }
    let s = std::str::from_utf8(field)
        .ok()?
        .trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
    if s.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(s, 8).ok()
}

fn parse_tar_cstr(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

fn parse_pax_path_override(pax_data: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(pax_data);
    for line in text.lines() {
        if let Some(val) = line
            .split_once(' ')
            .and_then(|(_, kv)| kv.strip_prefix("path="))
            .filter(|v| !v.is_empty())
        {
            return Some(val.to_string());
        }
    }
    None
}

fn parse_tar_records_v18(tar_bytes: &[u8]) -> Vec<(String, usize, usize)> {
    // Returns (entry_name, data_offset, data_len)
    let mut out = Vec::new();
    let mut cur = 0usize;
    let mut next_long_name: Option<String> = None;

    while cur + 512 <= tar_bytes.len() && out.len() < 20_000 {
        let hdr = &tar_bytes[cur..cur + 512];
        if hdr.iter().all(|&b| b == 0) {
            break;
        }
        let size = parse_tar_octal_or_base256(&hdr[124..136]).unwrap_or(0) as usize;
        let typeflag = hdr[156];
        let data_start = cur + 512;
        let Some(data_end) = data_start.checked_add(size).filter(|&e| e <= tar_bytes.len()) else {
            break;
        };
        let padded = size.div_ceil(512) * 512;
        cur = data_start.saturating_add(padded);

        match typeflag {
            b'L' => {
                // GNU LongLink filename
                next_long_name = Some(parse_tar_cstr(&tar_bytes[data_start..data_end]));
                continue;
            }
            b'x' => {
                // PAX extended header
                if let Some(p) = parse_pax_path_override(&tar_bytes[data_start..data_end]) {
                    next_long_name = Some(p);
                }
                continue;
            }
            b'0' | 0 => {
                let name = if let Some(ov) = next_long_name.take() {
                    ov
                } else {
                    let base = parse_tar_cstr(&hdr[0..100]);
                    let prefix = parse_tar_cstr(&hdr[345..500]);
                    if !prefix.is_empty() {
                        format!("{prefix}/{base}")
                    } else {
                        base
                    }
                };
                out.push((name, data_start, size));
            }
            _ => {
                next_long_name = None;
            }
        }
    }
    out
}

fn is_tar_family_path(path: &Path) -> Option<&'static str> {
    let lower = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Some("TAR.GZ")
    } else if lower.ends_with(".tar.zst") || lower.ends_with(".tzst") {
        Some("TAR.ZST")
    } else if lower.ends_with(".tar") {
        Some("TAR")
    } else {
        None
    }
}

fn load_tar_bytes_in_memory_v18(archive_path: &Path) -> PlatformResult<(Vec<u8>, &'static str)> {
    const MAX_TAR_DECOMP_BYTES: usize = 256 * 1024 * 1024;
    let raw = fs::read(archive_path)
        .map_err(|e| PlatformError::Storage(format!("读取归档文件失败: {e}")))?;
    if raw.len() >= 4 && raw[0] == 0x1F && raw[1] == 0x8B {
        let tar = decompress_gzip_stream_v18(&raw, MAX_TAR_DECOMP_BYTES)
            .ok_or_else(|| PlatformError::Image("解压 .tar.gz / .tgz 归档失败".to_string()))?;
        Ok((tar, "TAR.GZ"))
    } else if raw.len() >= 4 && raw[0..4] == [0x28, 0xB5, 0x2F, 0xFD] {
        let tar = crate::photo_v17_pro::decompress_zstd_v18(&raw, MAX_TAR_DECOMP_BYTES)
            .ok_or_else(|| PlatformError::Image("解压 .tar.zst 归档失败".to_string()))?;
        Ok((tar, "TAR.ZST"))
    } else {
        Ok((raw, "TAR"))
    }
}

fn inspect_tar_archive_v18(archive_path: &Path) -> PlatformResult<ArchiveInspectResult> {
    let (tar_bytes, fmt_label) = load_tar_bytes_in_memory_v18(archive_path)?;
    let records = parse_tar_records_v18(&tar_bytes);
    let mut entries = Vec::new();
    for (raw_name, _, size) in records {
        let Some((dp, fp, fname, fmt)) = validate_safe_archive_entry_name(&raw_name) else {
            continue;
        };
        entries.push(ArchivePhotoEntry {
            index: 0,
            entry_path: raw_name,
            display_path: dp,
            folder_path: fp,
            file_name: fname,
            format_label: fmt,
            compressed_bytes: 0,
            uncompressed_bytes: size as u64,
        });
    }
    Ok(sort_and_finalize_archive_entries(
        archive_path,
        fmt_label.to_string(),
        entries,
    ))
}

fn read_tar_single_entry_bytes_v18(archive_path: &Path, entry_path: &str) -> PlatformResult<Vec<u8>> {
    let (tar_bytes, _) = load_tar_bytes_in_memory_v18(archive_path)?;
    let records = parse_tar_records_v18(&tar_bytes);
    let target_norm = entry_path.replace('\\', "/");
    for (raw_name, off, size) in records {
        if raw_name == entry_path || raw_name.replace('\\', "/") == target_norm {
            if (size as u64) > MAX_ARCHIVE_ENTRY_BYTES {
                return Err(PlatformError::Image("单张归档图片体积超过 64 MB 限制".to_string()));
            }
            return Ok(tar_bytes[off..off + size].to_vec());
        }
    }
    Err(PlatformError::Image("未在 TAR 归档中找到指定图片条目".to_string()))
}

/// Inspects a `.zip`, `.cbz`, `.7z`, `.rar`, `.cbr`, `.epub`, `.tar`, `.tar.gz`/`.tgz`, or
/// `.tar.zst` archive in memory / streaming mode without writing temporary files to disk.
pub fn inspect_photo_archive(archive_path: &Path) -> PlatformResult<ArchiveInspectResult> {
    let meta = fs::metadata(archive_path)
        .map_err(|e| PlatformError::Storage(format!("无法访问压缩包文件: {e}")))?;
    if !meta.is_file() {
        return Err(PlatformError::Storage("所选压缩包文件不存在".to_string()));
    }
    if meta.len() > MAX_ARCHIVE_FILE_BYTES {
        return Err(PlatformError::Storage(
            "压缩包体积超过 2 GB 安全上限".to_string(),
        ));
    }
    if !is_supported_photo_archive_path(archive_path) {
        return Err(PlatformError::Image(
            "仅支持直读 .zip / .cbz / .7z / .rar / .cbr / .epub / .tar / .tar.gz / .tgz / .tar.zst 漫画与图包格式".to_string(),
        ));
    }

    if let Ok(probe) = crate::photo_v17_pro::probe_archive_encryption_file(archive_path) {
        if probe.is_encrypted {
            return Err(PlatformError::Image(format!(
                "{}该 {} 压缩包已使用 {} 加密，请输入密码在内存中安全解锁",
                crate::photo_v17_pro::ARCHIVE_PASSWORD_REQUIRED_PREFIX,
                probe.format,
                probe.scheme
            )));
        }
    }

    let ext_upper = archive_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| "ZIP".to_string());

    // 1. EPUB OPF spine/manifest ordered reader
    if ext_upper == "EPUB" {
        return inspect_epub_archive_entries(archive_path);
    }

    // 2. Pure-Rust TAR / TAR.GZ / TGZ / TAR.ZST reader
    if is_tar_family_path(archive_path).is_some() {
        return inspect_tar_archive_v18(archive_path);
    }

    // 3. PKZIP / CBZ
    if is_pkzip_magic(archive_path) {
        return inspect_zip_archive_entries(archive_path, ext_upper);
    }
    if matches!(ext_upper.as_str(), "ZIP" | "CBZ") {
        if let Ok(res) = inspect_zip_archive_entries(archive_path, ext_upper.clone()) {
            return Ok(res);
        }
    }

    // 4. Pure-Rust 7z in-memory reader (BZip2 / PPMdH / BCJ / BCJ2 / LZMA / LZMA2) before OS tar fallback
    if ext_upper == "7Z" {
        if let Some(res) = crate::photo_v17_pro::inspect_7z_in_memory_v18(archive_path) {
            return Ok(res);
        }
    }

    inspect_archive_via_os_tar(archive_path, ext_upper)
}

fn read_zip_single_entry_bytes(archive_path: &Path, entry_path: &str) -> PlatformResult<Vec<u8>> {
    let file = fs::File::open(archive_path)
        .map_err(|e| PlatformError::Storage(format!("无法打开压缩包文件: {e}")))?;
    let mut archive = zip::ZipArchive::new(BufReader::new(file))
        .map_err(|e| PlatformError::Image(format!("读取压缩包索引失败: {e}")))?;

    let target_norm = entry_path.replace('\\', "/");
    let target_idx = {
        let mut found = None;
        for i in 0..archive.len() {
            if let Ok(zf) = archive.by_index(i) {
                if zf.name() == entry_path || zf.name().replace('\\', "/") == target_norm {
                    found = Some(i);
                    break;
                }
            }
        }
        found
    }
    .ok_or_else(|| PlatformError::Image("未在压缩包内找到指定图片条目".to_string()))?;

    let zf_res = archive.by_index(target_idx);
    let zf = match zf_res {
        Ok(f) => f,
        Err(_) => {
            // Extended pure-Rust ZIP decoder fallback for Deflate64 (9), BZip2 (12), LZMA (14), Zstd (93)
            let zip_bytes = fs::read(archive_path)
                .map_err(|e| PlatformError::Storage(format!("读取压缩包字节流失败: {e}")))?;
            return crate::photo_v17_pro::decompress_zip_entry_unencrypted_v18(
                &zip_bytes,
                entry_path,
            );
        }
    };
    if zf.size() > MAX_ARCHIVE_ENTRY_BYTES {
        return Err(PlatformError::Image(
            "单张压缩图片解压体积超过 64 MB 安全限制".to_string(),
        ));
    }

    let cap = (zf.size().min(16 * 1024 * 1024)) as usize;
    let mut buf = Vec::with_capacity(cap.max(4096));
    zf.take(MAX_ARCHIVE_ENTRY_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| PlatformError::Image(format!("流式解压图片条目失败: {e}")))?;
    if (buf.len() as u64) > MAX_ARCHIVE_ENTRY_BYTES {
        return Err(PlatformError::Image(
            "单张压缩图片解压体积超过 64 MB 安全限制".to_string(),
        ));
    }
    Ok(buf)
}

fn stream_tar_single_entry_attempt(
    tar_bin: &Path,
    safe_arc: &Path,
    member_arg: &str,
) -> PlatformResult<Option<Vec<u8>>> {
    let mut cmd = Command::new(tar_bin);
    apply_headless_command_flags(&mut cmd);
    cmd.arg("-xOf")
        .arg(safe_arc)
        .arg("--")
        .arg(member_arg)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| PlatformError::Storage(format!("启动系统流式解压失败: {e}")))?;

    let mut buf = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout
            .take(MAX_ARCHIVE_ENTRY_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| PlatformError::Image(format!("读取压缩图片字节流失败: {e}")))?;
    }
    if (buf.len() as u64) > MAX_ARCHIVE_ENTRY_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        return Err(PlatformError::Image(
            "单张压缩图片解压体积超过 64 MB 安全限制".to_string(),
        ));
    }
    let status = child
        .wait()
        .map_err(|e| PlatformError::Storage(format!("等待流式解压结束失败: {e}")))?;
    if status.success() && !buf.is_empty() {
        Ok(Some(buf))
    } else {
        Ok(None)
    }
}

fn read_os_tar_single_entry_bytes(
    archive_path: &Path,
    entry_path: &str,
) -> PlatformResult<Vec<u8>> {
    let safe_arc = safe_archive_cli_arg(archive_path)?;
    let tar_bin = resolve_os_tar_executable();

    if let Some(bytes) = stream_tar_single_entry_attempt(&tar_bin, &safe_arc, entry_path)? {
        return Ok(bytes);
    }

    if entry_path.contains(['[', ']', '*', '?', '\\']) {
        let escaped = escape_tar_glob_pattern(entry_path);
        if let Some(bytes) = stream_tar_single_entry_attempt(&tar_bin, &safe_arc, &escaped)? {
            return Ok(bytes);
        }
    }

    Err(PlatformError::Image(
        "无法从压缩包流式读取该图片条目（文件可能已加密或损坏）".to_string(),
    ))
}

fn frame_has_translucent_alpha(frame: &RgbaFrame) -> bool {
    frame.rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 255)
}

/// Streams and decodes a single image entry from `.zip`/`.cbz`/`.7z`/`.rar`/`.cbr` with zero
/// temp-directory extraction, returning a ready-to-render base64 PNG/JPEG data URL and `RgbaFrame`.
pub fn decode_photo_archive_entry(
    archive_path: &Path,
    entry_path: &str,
    max_edge: u32,
) -> PlatformResult<ArchiveDecodedEntry> {
    if !archive_path.is_file() || !is_supported_photo_archive_path(archive_path) {
        return Err(PlatformError::Image("无效的压缩包文件路径".to_string()));
    }
    let (_, _, file_name, fmt_hint) = validate_safe_archive_entry_name(entry_path)
        .ok_or_else(|| PlatformError::Image("非法的压缩包内部图片路径".to_string()))?;

    let raw_bytes = if is_tar_family_path(archive_path).is_some() {
        read_tar_single_entry_bytes_v18(archive_path, entry_path)?
    } else if is_pkzip_magic(archive_path) {
        read_zip_single_entry_bytes(archive_path, entry_path)?
    } else if archive_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("7z"))
    {
        let maybe_7z = fs::read(archive_path)
            .ok()
            .and_then(|b| crate::photo_v17_pro::extract_7z_entry_in_memory_v18(&b, entry_path));
        if let Some(b) = maybe_7z {
            b
        } else {
            read_os_tar_single_entry_bytes(archive_path, entry_path)?
        }
    } else {
        match read_zip_single_entry_bytes(archive_path, entry_path) {
            Ok(b) => b,
            Err(_) => read_os_tar_single_entry_bytes(archive_path, entry_path)?,
        }
    };

    let safe_max = max_edge.clamp(256, 4096);
    let ext_lower = fmt_hint.to_ascii_lowercase();
    let decoded = decode_photo_pro_universal_bytes(&raw_bytes, Some(&ext_lower), safe_max)?;

    // Use lossless PNG when transparency is present or dimensions are compact; high-quality JPEG
    // for large opaque comic/photo pages so rapid Left/Right page turning stays instantaneous.
    let use_png = frame_has_translucent_alpha(&decoded.frame)
        || (decoded.frame.width.max(decoded.frame.height) <= 900
            && matches!(ext_lower.as_str(), "png" | "gif" | "ico" | "svg"));
    let data_url = if use_png {
        let png = encode_rgba_png_fast(&decoded.frame)?;
        format!("data:image/png;base64,{}", encode_base64_std(&png))
    } else {
        let jpg = encode_photo_bytes(&decoded.frame, PhotoExportFormat::Jpeg, 92)?;
        format!("data:image/jpeg;base64,{}", encode_base64_std(&jpg))
    };

    let width = decoded.frame.width;
    let height = decoded.frame.height;
    Ok(ArchiveDecodedEntry {
        archive_path: archive_path.to_string_lossy().into_owned(),
        entry_path: entry_path.to_string(),
        file_name,
        format_label: decoded.format_label,
        width,
        height,
        original_width: decoded.original_width,
        original_height: decoded.original_height,
        data_url,
        frame: decoded.frame,
    })
}

// =============================================================================
// 2. Multi-Photo Animated GIF Synthesizer + 4/6/9-Grid Slicer + 6 Magazine Collages
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnimatedGifComposeOptions {
    pub fps: u32,
    pub max_edge: u32,
    pub playback_mode: String, // "normal" | "pingpong" | "reverse"
    pub fit_mode: String,      // "contain" | "cover"
    pub background_hex: String,
}

impl Default for AnimatedGifComposeOptions {
    fn default() -> Self {
        Self {
            fps: 8,
            max_edge: 640,
            playback_mode: "normal".to_string(),
            fit_mode: "contain".to_string(),
            background_hex: "#0F172A".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnimatedGifComposeOutput {
    pub gif_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
    pub fps: u32,
}

fn fit_frame_onto_solid_canvas(
    src: &RgbaFrame,
    canvas_w: u32,
    canvas_h: u32,
    bg_rgb: [u8; 3],
    cover: bool,
) -> PlatformResult<RgbaFrame> {
    let mut out = vec![0u8; (canvas_w as usize) * (canvas_h as usize) * 4];
    for px in out.as_chunks_mut::<4>().0 {
        *px = [bg_rgb[0], bg_rgb[1], bg_rgb[2], 255];
    }
    if src.width == 0 || src.height == 0 {
        return RgbaFrame::new(canvas_w, canvas_h, out);
    }

    let src_ratio = f64::from(src.width) / f64::from(src.height);
    let dst_ratio = f64::from(canvas_w) / f64::from(canvas_h);

    if cover {
        let (cx, cy, cw, ch) = if src_ratio > dst_ratio {
            let w = ((f64::from(src.height) * dst_ratio).round() as u32).clamp(1, src.width);
            ((src.width - w) / 2, 0, w, src.height)
        } else {
            let h = ((f64::from(src.width) / dst_ratio).round() as u32).clamp(1, src.height);
            (0, (src.height - h) / 2, src.width, h)
        };
        let cropped = crop_rgba(
            src,
            RectArea {
                x: cx as i32,
                y: cy as i32,
                width: cw,
                height: ch,
            },
        )?;
        let scaled = resize_rgba_bilinear_platform(&cropped, canvas_w, canvas_h);
        for (s, d) in scaled
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(out.as_chunks_mut::<4>().0.iter_mut())
        {
            let a = u16::from(s[3]);
            let inv = 255 - a;
            d[0] = ((u16::from(s[0]) * a + u16::from(bg_rgb[0]) * inv + 127) / 255) as u8;
            d[1] = ((u16::from(s[1]) * a + u16::from(bg_rgb[1]) * inv + 127) / 255) as u8;
            d[2] = ((u16::from(s[2]) * a + u16::from(bg_rgb[2]) * inv + 127) / 255) as u8;
            d[3] = 255;
        }
    } else {
        let scale = (f64::from(canvas_w) / f64::from(src.width))
            .min(f64::from(canvas_h) / f64::from(src.height));
        let dw = ((f64::from(src.width) * scale).round() as u32).clamp(1, canvas_w);
        let dh = ((f64::from(src.height) * scale).round() as u32).clamp(1, canvas_h);
        let scaled = resize_rgba_bilinear_platform(src, dw, dh);
        let ox = (canvas_w - dw) / 2;
        let oy = (canvas_h - dh) / 2;
        for y in 0..dh {
            for x in 0..dw {
                let si = ((y * dw + x) * 4) as usize;
                let di = (((oy + y) * canvas_w + (ox + x)) * 4) as usize;
                let a = u16::from(scaled.rgba[si + 3]);
                let inv = 255 - a;
                out[di] =
                    ((u16::from(scaled.rgba[si]) * a + u16::from(bg_rgb[0]) * inv + 127) / 255)
                        as u8;
                out[di + 1] =
                    ((u16::from(scaled.rgba[si + 1]) * a + u16::from(bg_rgb[1]) * inv + 127) / 255)
                        as u8;
                out[di + 2] =
                    ((u16::from(scaled.rgba[si + 2]) * a + u16::from(bg_rgb[2]) * inv + 127) / 255)
                        as u8;
                out[di + 3] = 255;
            }
        }
    }

    RgbaFrame::new(canvas_w, canvas_h, out)
}

/// Synthesizes an animated looping GIF89a from multiple source frames with configurable FPS
/// (`1..=24`), max edge (`240..=1280`), and normal / reverse / ping-pong playback sequence.
pub fn compose_multi_photo_animated_gif(
    frames: &[RgbaFrame],
    opts: &AnimatedGifComposeOptions,
) -> PlatformResult<AnimatedGifComposeOutput> {
    if frames.is_empty() {
        return Err(PlatformError::Image(
            "请至少添加 2 张图片以合成动态 GIF".to_string(),
        ));
    }
    let safe_fps = opts.fps.clamp(1, 24);
    let safe_edge = opts.max_edge.clamp(240, 1280);
    let first = &frames[0];
    let first_max = first.width.max(first.height).max(1);
    let scale = if first_max > safe_edge {
        f64::from(safe_edge) / f64::from(first_max)
    } else {
        (f64::from(safe_edge) / f64::from(first_max)).min(1.0)
    };
    let canvas_w = ((f64::from(first.width) * scale).round() as u32).clamp(16, safe_edge);
    let canvas_h = ((f64::from(first.height) * scale).round() as u32).clamp(16, safe_edge);

    let bg_rgb = parse_hex_color_rgb(&opts.background_hex, [15, 23, 42]);
    let cover = opts.fit_mode.trim().eq_ignore_ascii_case("cover");

    let mut normalized: Vec<RgbaFrame> = Vec::with_capacity(frames.len());
    for f in frames.iter().take(120) {
        normalized.push(fit_frame_onto_solid_canvas(
            f, canvas_w, canvas_h, bg_rgb, cover,
        )?);
    }

    let mode = opts.playback_mode.trim().to_ascii_lowercase();
    let ordered_indices: Vec<usize> = match mode.as_str() {
        "reverse" => (0..normalized.len()).rev().collect(),
        "pingpong" | "ping_pong" => {
            let mut seq: Vec<usize> = (0..normalized.len()).collect();
            if normalized.len() >= 3 {
                seq.extend((1..normalized.len() - 1).rev());
            }
            seq
        }
        _ => (0..normalized.len()).collect(),
    };

    let slice_refs: Vec<&[u8]> = ordered_indices
        .iter()
        .map(|&idx| normalized[idx].rgba.as_slice())
        .collect();

    let gif_bytes = encode_gif89a(&slice_refs, canvas_w as u16, canvas_h as u16, safe_fps)
        .map_err(PlatformError::Image)?;

    Ok(AnimatedGifComposeOutput {
        gif_bytes,
        width: canvas_w,
        height: canvas_h,
        frame_count: slice_refs.len() as u32,
        fps: safe_fps,
    })
}

#[derive(Debug, Clone)]
pub struct SocialGridSliceTile {
    pub index_1based: u32,
    pub row: u32,
    pub col: u32,
    pub frame: RgbaFrame,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SocialGridSliceOptionsV18 {
    pub rows: u32,             // 1..=12
    pub cols: u32,             // 1..=12
    pub square_cells: bool,
    pub corner_radius_px: u32, // 0..=160 optional rounded corners per tile
    pub outer_padding_px: u32, // 0..=160 optional poster frame padding per tile
    pub gap_px: u32,           // 0..=120 optional gutter spacing trimmed between cells
    pub background_hex: String,
}

impl Default for SocialGridSliceOptionsV18 {
    fn default() -> Self {
        Self {
            rows: 3,
            cols: 3,
            square_cells: true,
            corner_radius_px: 0,
            outer_padding_px: 0,
            gap_px: 0,
            background_hex: "#FFFFFF".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SmartLongPageOptionsV18 {
    pub aspect_preset: String, // "3:4" | "9:16" | "1:1" | "A4" | "custom"
    pub custom_page_height: Option<u32>,
    pub search_band_pct: f32, // default 0.12 (±12%)
    pub corner_radius_px: u32,
    pub outer_padding_px: u32,
    pub background_hex: String,
}

impl Default for SmartLongPageOptionsV18 {
    fn default() -> Self {
        Self {
            aspect_preset: "3:4".to_string(),
            custom_page_height: None,
            search_band_pct: 0.12,
            corner_radius_px: 0,
            outer_padding_px: 0,
            background_hex: "#FFFFFF".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SmartLongPageTile {
    pub page_index_1based: u32,
    pub start_y: u32,
    pub end_y: u32,
    pub cut_score: f32,
    pub frame: RgbaFrame,
}

/// Applies optional anti-aliased rounded corners and outer poster frame padding to a tile.
pub fn apply_rounded_poster_frame_v18(
    tile: &RgbaFrame,
    corner_radius_px: u32,
    outer_padding_px: u32,
    background_hex: &str,
) -> PlatformResult<RgbaFrame> {
    let rad = corner_radius_px.min(tile.width.min(tile.height) / 2);
    let pad = outer_padding_px.min(160);
    if rad == 0 && pad == 0 {
        return Ok(tile.clone());
    }
    let transparent_bg = background_hex.trim().eq_ignore_ascii_case("transparent");
    let bg_rgb = parse_hex_color_rgb(background_hex, [255, 255, 255]);
    let bg_rgba = if transparent_bg {
        [0u8, 0, 0, 0]
    } else {
        [bg_rgb[0], bg_rgb[1], bg_rgb[2], 255]
    };

    let out_w = tile.width.saturating_add(pad * 2);
    let out_h = tile.height.saturating_add(pad * 2);
    let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    for px in out.as_chunks_mut::<4>().0 {
        *px = bg_rgba;
    }

    let tw = tile.width as f32;
    let th = tile.height as f32;
    let rf = rad as f32;

    for y in 0..tile.height {
        let fy = y as f32 + 0.5;
        for x in 0..tile.width {
            let fx = x as f32 + 0.5;
            let cov = if rad == 0 {
                1.0f32
            } else {
                let dx = if fx < rf {
                    rf - fx
                } else if fx > tw - rf {
                    fx - (tw - rf)
                } else {
                    0.0
                };
                let dy = if fy < rf {
                    rf - fy
                } else if fy > th - rf {
                    fy - (th - rf)
                } else {
                    0.0
                };
                if dx > 0.0 && dy > 0.0 {
                    let dist = (dx * dx + dy * dy).sqrt();
                    (rf + 0.5 - dist).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            };
            let si = ((y as usize) * (tile.width as usize) + (x as usize)) * 4;
            let di = (((y + pad) as usize) * (out_w as usize) + ((x + pad) as usize)) * 4;
            let sa = (f32::from(tile.rgba[si + 3]) * cov).round().clamp(0.0, 255.0) as u16;
            if transparent_bg {
                out[di] = tile.rgba[si];
                out[di + 1] = tile.rgba[si + 1];
                out[di + 2] = tile.rgba[si + 2];
                out[di + 3] = sa as u8;
            } else {
                let inv = 255 - sa;
                out[di] = ((u16::from(tile.rgba[si]) * sa + u16::from(bg_rgb[0]) * inv + 127)
                    / 255) as u8;
                out[di + 1] = ((u16::from(tile.rgba[si + 1]) * sa
                    + u16::from(bg_rgb[1]) * inv
                    + 127)
                    / 255) as u8;
                out[di + 2] = ((u16::from(tile.rgba[si + 2]) * sa
                    + u16::from(bg_rgb[2]) * inv
                    + 127)
                    / 255) as u8;
                out[di + 3] = 255;
            }
        }
    }
    RgbaFrame::new(out_w, out_h, out)
}

/// Splits a single image losslessly into a custom `N×M` (`1..=12 × 1..=12`) numbered grid,
/// supporting `1×N` horizontal swipe cards, optional cell corner radius, outer poster padding,
/// inter-cell gap spacing, and background hex color.
pub fn slice_image_custom_grid_v18(
    src: &RgbaFrame,
    opts: &SocialGridSliceOptionsV18,
) -> PlatformResult<Vec<SocialGridSliceTile>> {
    let rows = opts.rows;
    let cols = opts.cols;
    if !(1..=12).contains(&rows) || !(1..=12).contains(&cols) {
        return Err(PlatformError::Image(
            "自定义宫格切图支持 1×1 至 12×12 任意行列组合（含 1×N 横滑卡片）".to_string(),
        ));
    }
    if src.width < cols * 4 || src.height < rows * 4 {
        return Err(PlatformError::Image(
            "原图尺寸过小，无法进行高清宫格切分".to_string(),
        ));
    }

    let safe_gap = opts
        .gap_px
        .min(120)
        .min(if cols > 1 { src.width / (cols * 3) } else { 120 })
        .min(if rows > 1 { src.height / (rows * 3) } else { 120 });
    let usable_w = src.width.saturating_sub(safe_gap * cols.saturating_sub(1));
    let usable_h = src.height.saturating_sub(safe_gap * rows.saturating_sub(1));

    let (crop_x, crop_y, cell_w, cell_h) = if opts.square_cells {
        let side = (usable_w / cols).min(usable_h / rows).max(1);
        let total_w = side * cols + safe_gap * cols.saturating_sub(1);
        let total_h = side * rows + safe_gap * rows.saturating_sub(1);
        (
            src.width.saturating_sub(total_w) / 2,
            src.height.saturating_sub(total_h) / 2,
            side,
            side,
        )
    } else {
        let cw = (usable_w / cols).max(1);
        let ch = (usable_h / rows).max(1);
        let total_w = cw * cols + safe_gap * cols.saturating_sub(1);
        let total_h = ch * rows + safe_gap * rows.saturating_sub(1);
        (
            src.width.saturating_sub(total_w) / 2,
            src.height.saturating_sub(total_h) / 2,
            cw,
            ch,
        )
    };

    let mut tiles = Vec::with_capacity((rows * cols) as usize);
    let mut seq = 1u32;
    for r in 0..rows {
        for c in 0..cols {
            let raw_tile = crop_rgba(
                src,
                RectArea {
                    x: (crop_x + c * (cell_w + safe_gap)) as i32,
                    y: (crop_y + r * (cell_h + safe_gap)) as i32,
                    width: cell_w,
                    height: cell_h,
                },
            )?;
            let framed = apply_rounded_poster_frame_v18(
                &raw_tile,
                opts.corner_radius_px,
                opts.outer_padding_px,
                &opts.background_hex,
            )?;
            tiles.push(SocialGridSliceTile {
                index_1based: seq,
                row: r,
                col: c,
                frame: framed,
            });
            seq += 1;
        }
    }
    Ok(tiles)
}

/// Splits a single image losslessly into an arbitrary `rows × cols` (`1..=12 × 1..=12`) numbered
/// tile sequence (including `2×2`, `2×3`, `3×3`, `1×N` swipe cards, etc.).
pub fn slice_image_social_grid_rgba(
    src: &RgbaFrame,
    rows: u32,
    cols: u32,
    square_cells: bool,
) -> PlatformResult<Vec<SocialGridSliceTile>> {
    slice_image_custom_grid_v18(
        src,
        &SocialGridSliceOptionsV18 {
            rows,
            cols,
            square_cells,
            ..Default::default()
        },
    )
}

/// Smart seam-aware Long-Image Auto-Paging Cutter: splits tall scrolling captures by target aspect
/// ratio (`3:4`, `9:16`, `1:1`, `A4`, or `custom`) while searching `±12%` around each ideal cut Y
/// for the lowest horizontal gradient & uniform-color seam so text lines are never cut in half!
pub fn slice_long_image_smart_pages_v18(
    src: &RgbaFrame,
    opts: &SmartLongPageOptionsV18,
) -> PlatformResult<Vec<SmartLongPageTile>> {
    if src.width < 16 || src.height < 16 {
        return Err(PlatformError::Image("原图尺寸过小，无法执行智能分页切图".to_string()));
    }
    let w = src.width as usize;
    let h = src.height as usize;

    let ideal_h: u32 = match opts.aspect_preset.trim().to_ascii_uppercase().as_str() {
        "9:16" => ((f64::from(src.width) * 16.0) / 9.0).round() as u32,
        "1:1" => src.width,
        "A4" => (f64::from(src.width) * 1.414_213_56).round() as u32,
        "CUSTOM" => opts
            .custom_page_height
            .unwrap_or((src.width * 4) / 3)
            .clamp(64, src.height),
        _ => ((f64::from(src.width) * 4.0) / 3.0).round() as u32, // "3:4" default
    }
    .max(64);

    // Precompute horizontal gradient + row variance + vertical transition energy for every scanline
    let mut row_energy = vec![0.0f32; h];
    let step_x = (w / 512).max(1);
    for (y, energy_slot) in row_energy.iter_mut().enumerate() {
        let row_off = y * w * 4;
        let mut grad_sum = 0.0f32;
        let mut v_grad_sum = 0.0f32;
        let mut mean_r = 0.0f32;
        let mut mean_g = 0.0f32;
        let mut mean_b = 0.0f32;
        let mut samples = 0usize;
        let mut prev_luma = 0.0f32;

        let mut x = 0usize;
        while x < w {
            let i = row_off + x * 4;
            let r = f32::from(src.rgba[i]);
            let g = f32::from(src.rgba[i + 1]);
            let b = f32::from(src.rgba[i + 2]);
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            if samples > 0 {
                grad_sum += (luma - prev_luma).abs();
            }
            if y > 0 {
                let up = (y - 1) * w * 4 + x * 4;
                let ul = 0.299 * f32::from(src.rgba[up])
                    + 0.587 * f32::from(src.rgba[up + 1])
                    + 0.114 * f32::from(src.rgba[up + 2]);
                v_grad_sum += (luma - ul).abs();
            }
            mean_r += r;
            mean_g += g;
            mean_b += b;
            prev_luma = luma;
            samples += 1;
            x += step_x;
        }
        let inv = 1.0 / (samples.max(1) as f32);
        mean_r *= inv;
        mean_g *= inv;
        mean_b *= inv;

        let mut var_sum = 0.0f32;
        x = 0;
        while x < w {
            let i = row_off + x * 4;
            var_sum += (f32::from(src.rgba[i]) - mean_r).abs()
                + (f32::from(src.rgba[i + 1]) - mean_g).abs()
                + (f32::from(src.rgba[i + 2]) - mean_b).abs();
            x += step_x;
        }
        *energy_slot =
            (grad_sum * inv) * 2.2 + (var_sum * inv) * 0.65 + (v_grad_sum * inv) * 0.35;
    }

    let band_pct = opts.search_band_pct.clamp(0.02, 0.25);
    let band = ((ideal_h as f32) * band_pct).round() as u32;
    let mut tiles = Vec::new();
    let mut cur_y = 0u32;
    let mut page_idx = 1u32;

    while cur_y < src.height && tiles.len() < 120 {
        let remaining = src.height - cur_y;
        if remaining <= ideal_h.saturating_add(band / 2) {
            let raw = crop_rgba(
                src,
                RectArea {
                    x: 0,
                    y: cur_y as i32,
                    width: src.width,
                    height: remaining,
                },
            )?;
            let framed = apply_rounded_poster_frame_v18(
                &raw,
                opts.corner_radius_px,
                opts.outer_padding_px,
                &opts.background_hex,
            )?;
            tiles.push(SmartLongPageTile {
                page_index_1based: page_idx,
                start_y: cur_y,
                end_y: src.height,
                cut_score: 0.0,
                frame: framed,
            });
            break;
        }

        let target_y = cur_y.saturating_add(ideal_h);
        let lo = target_y.saturating_sub(band).max(cur_y + 32);
        let hi = target_y.saturating_add(band).min(src.height.saturating_sub(16));

        let mut best_y = target_y.clamp(lo, hi);
        let mut best_cost = f32::INFINITY;
        let mut best_energy = 0.0f32;
        let norm_band = band.max(1) as f32;

        for y in lo..=hi {
            let e = row_energy[y as usize];
            let dist_penalty = ((y as f32 - target_y as f32).abs() / norm_band) * 0.4;
            let cost = e + dist_penalty;
            if cost < best_cost {
                best_cost = cost;
                best_energy = e;
                best_y = y;
            }
        }

        let slice_h = best_y.saturating_sub(cur_y).max(1);
        let raw = crop_rgba(
            src,
            RectArea {
                x: 0,
                y: cur_y as i32,
                width: src.width,
                height: slice_h,
            },
        )?;
        let framed = apply_rounded_poster_frame_v18(
            &raw,
            opts.corner_radius_px,
            opts.outer_padding_px,
            &opts.background_hex,
        )?;
        tiles.push(SmartLongPageTile {
            page_index_1based: page_idx,
            start_y: cur_y,
            end_y: best_y,
            cut_score: best_energy,
            frame: framed,
        });
        cur_y = best_y;
        page_idx += 1;
    }

    Ok(tiles)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MagazineCollageOptions {
    pub template_id: String,
    pub title_text: String,
    pub subtitle_text: String,
    pub canvas_width: u32,
}

impl Default for MagazineCollageOptions {
    fn default() -> Self {
        Self {
            template_id: "editorial_cover".to_string(),
            title_text: "VISUAL JOURNAL".to_string(),
            subtitle_text: "2026 EDITION".to_string(),
            canvas_width: 1600,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_magazine_photo_slot(
    canvas: &mut [u8],
    cw: u32,
    ch: u32,
    src: &RgbaFrame,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    border_px: u32,
    border_rgba: [u8; 4],
    shadow: bool,
) {
    if w < 8 || h < 8 || x >= cw || y >= ch {
        return;
    }
    let w = w.min(cw - x);
    let h = h.min(ch - y);

    if shadow {
        let sh_off = (cw / 160).clamp(4, 14);
        let sx1 = (x + sh_off).min(cw);
        let sy1 = (y + sh_off).min(ch);
        let sw = w.min(cw.saturating_sub(sx1));
        let sh = h.min(ch.saturating_sub(sy1));
        for ry in sy1..(sy1 + sh) {
            for rx in sx1..(sx1 + sw) {
                let idx = ((ry as usize) * (cw as usize) + (rx as usize)) * 4;
                canvas[idx] = ((u16::from(canvas[idx]) * 210) / 255) as u8;
                canvas[idx + 1] = ((u16::from(canvas[idx + 1]) * 210) / 255) as u8;
                canvas[idx + 2] = ((u16::from(canvas[idx + 2]) * 212) / 255) as u8;
            }
        }
    }

    if border_px > 0 {
        draw_filled_rect_rgba(canvas, cw, ch, x, y, w, h, border_rgba);
    }
    let inner_x = x + border_px.min(w / 4);
    let inner_y = y + border_px.min(h / 4);
    let inner_w = w.saturating_sub(border_px.min(w / 4) * 2).max(1);
    let inner_h = h.saturating_sub(border_px.min(h / 4) * 2).max(1);

    let bg = [border_rgba[0], border_rgba[1], border_rgba[2]];
    let Ok(fitted) = fit_frame_onto_solid_canvas(src, inner_w, inner_h, bg, true) else {
        return;
    };
    for ry in 0..inner_h {
        let dy = inner_y + ry;
        if dy >= ch {
            break;
        }
        for rx in 0..inner_w {
            let dx = inner_x + rx;
            if dx >= cw {
                break;
            }
            let si = ((ry * inner_w + rx) * 4) as usize;
            let di = ((dy * cw + dx) * 4) as usize;
            canvas[di..di + 4].copy_from_slice(&fitted.rgba[si..si + 4]);
        }
    }
}

/// Composes one of 6 high-DPI editorial magazine poster templates (`editorial_cover`,
/// `polaroid_diary`, `cinema_triptych`, `minimal_gallery`, `travel_grid_6`, `lookbook_duo`).
pub fn compose_magazine_collage_rgba(
    frames: &[RgbaFrame],
    opts: &MagazineCollageOptions,
) -> PlatformResult<RgbaFrame> {
    if frames.is_empty() {
        return Err(PlatformError::Image(
            "请至少选择 1 张照片后再生成画报拼图".to_string(),
        ));
    }
    let cw = opts.canvas_width.clamp(800, 2400);
    let tpl = opts.template_id.trim();
    let ch = match tpl {
        "cinema_triptych" => (cw * 5) / 4,
        "lookbook_duo" => (cw * 3) / 4,
        "minimal_gallery" => cw,
        _ => (cw * 4) / 3,
    };

    let bg_rgba = match tpl {
        "cinema_triptych" => [14u8, 17, 24, 255],
        "polaroid_diary" => [243, 239, 230, 255],
        "minimal_gallery" => [255, 255, 255, 255],
        "lookbook_duo" => [245, 243, 239, 255],
        _ => [250, 247, 242, 255],
    };

    let mut canvas = vec![0u8; (cw as usize) * (ch as usize) * 4];
    for px in canvas.as_chunks_mut::<4>().0 {
        *px = bg_rgba;
    }

    let pick = |idx: usize| -> &RgbaFrame { &frames[idx % frames.len()] };
    let pad = cw / 20;
    let gap = cw / 50;
    let txt_scale = (cw / 520).max(2);
    let title = if opts.title_text.trim().is_empty() {
        "VISUAL JOURNAL"
    } else {
        opts.title_text.trim()
    };
    let sub = if opts.subtitle_text.trim().is_empty() {
        "2026 EDITION"
    } else {
        opts.subtitle_text.trim()
    };

    match tpl {
        "polaroid_diary" => {
            let border = (cw / 64).max(10);
            let card_w = (cw - pad * 2 - gap) / 2;
            let card_h = (ch - pad * 2 - gap - cw / 10) / 2;
            for idx in 0..4usize {
                let col = (idx % 2) as u32;
                let row = (idx / 2) as u32;
                let x = pad + col * (card_w + gap);
                let y = pad + row * (card_h + gap);
                draw_magazine_photo_slot(
                    &mut canvas,
                    cw,
                    ch,
                    pick(idx),
                    x,
                    y,
                    card_w,
                    card_h,
                    border,
                    [255, 255, 255, 255],
                    true,
                );
                draw_filled_rect_rgba(
                    &mut canvas,
                    cw,
                    ch,
                    x,
                    y + card_h.saturating_sub(border * 2),
                    card_w,
                    border * 2,
                    [255, 255, 255, 255],
                );
            }
            let foot_y = ch - pad - 12 * txt_scale;
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                pad,
                foot_y,
                txt_scale,
                title,
                [42, 38, 34, 255],
            );
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                cw.saturating_sub(pad + 180 * txt_scale / 2),
                foot_y + 2 * txt_scale,
                (txt_scale - 1).max(1),
                sub,
                [120, 113, 108, 255],
            );
        }
        "cinema_triptych" => {
            let head_h = cw / 12;
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                pad,
                pad / 2 + 6,
                txt_scale,
                title,
                [241, 245, 249, 255],
            );
            let avail_h = ch - pad * 2 - head_h - gap * 2;
            let strip_h = avail_h / 3;
            let strip_w = cw - pad * 2;
            for row in 0..3usize {
                let y = pad + head_h + (row as u32) * (strip_h + gap);
                draw_magazine_photo_slot(
                    &mut canvas,
                    cw,
                    ch,
                    pick(row),
                    pad,
                    y,
                    strip_w,
                    strip_h,
                    2,
                    [51, 65, 85, 255],
                    false,
                );
            }
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                pad,
                ch.saturating_sub(pad / 2 + 8 * txt_scale),
                (txt_scale - 1).max(1),
                sub,
                [148, 163, 184, 255],
            );
        }
        "minimal_gallery" => {
            let usable_w = cw - pad * 2;
            let hero_h = (ch - pad * 2 - gap - cw / 12) * 62 / 100;
            let thumb_y = pad + hero_h + gap;
            let thumb_h = (ch - pad * 2 - gap - cw / 12).saturating_sub(hero_h);
            let thumb_w = (usable_w - gap * 2) / 3;
            draw_magazine_photo_slot(
                &mut canvas,
                cw,
                ch,
                pick(0),
                pad,
                pad,
                usable_w,
                hero_h,
                0,
                [255, 255, 255, 255],
                false,
            );
            for col in 0..3usize {
                let tx = pad + (col as u32) * (thumb_w + gap);
                draw_magazine_photo_slot(
                    &mut canvas,
                    cw,
                    ch,
                    pick(col + 1),
                    tx,
                    thumb_y,
                    thumb_w,
                    thumb_h,
                    0,
                    [255, 255, 255, 255],
                    false,
                );
            }
            let line_y = ch - pad - 10 * txt_scale;
            draw_filled_rect_rgba(&mut canvas, cw, ch, pad, line_y - 8, usable_w, 1, [203, 213, 225, 255]);
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                pad,
                line_y,
                txt_scale,
                title,
                [15, 23, 42, 255],
            );
        }
        "travel_grid_6" => {
            let head_h = cw / 11;
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                pad,
                pad / 2 + 8,
                txt_scale + 1,
                title,
                [28, 25, 23, 255],
            );
            draw_filled_rect_rgba(
                &mut canvas,
                cw,
                ch,
                pad,
                pad / 2 + 8 + 9 * (txt_scale + 1),
                cw - pad * 2,
                2,
                [28, 25, 23, 255],
            );
            let top_y = pad + head_h;
            let body_h = ch - top_y - pad;
            let row_h = (body_h - gap * 2) / 3;
            let half_w = (cw - pad * 2 - gap) / 2;
            let third_w = (cw - pad * 2 - gap * 2) / 3;
            // Row 0: 2 wide heroes
            for c in 0..2usize {
                draw_magazine_photo_slot(
                    &mut canvas,
                    cw,
                    ch,
                    pick(c),
                    pad + (c as u32) * (half_w + gap),
                    top_y,
                    half_w,
                    row_h,
                    4,
                    [255, 255, 255, 255],
                    false,
                );
            }
            // Row 1: 3 squares
            for c in 0..3usize {
                draw_magazine_photo_slot(
                    &mut canvas,
                    cw,
                    ch,
                    pick(c + 2),
                    pad + (c as u32) * (third_w + gap),
                    top_y + row_h + gap,
                    third_w,
                    row_h,
                    4,
                    [255, 255, 255, 255],
                    false,
                );
            }
            // Row 2: 1 panoramic wide banner
            draw_magazine_photo_slot(
                &mut canvas,
                cw,
                ch,
                pick(5),
                pad,
                top_y + (row_h + gap) * 2,
                cw - pad * 2,
                row_h,
                4,
                [255, 255, 255, 255],
                false,
            );
        }
        "lookbook_duo" => {
            let left_w = (cw * 54) / 100;
            draw_magazine_photo_slot(
                &mut canvas,
                cw,
                ch,
                pick(0),
                0,
                0,
                left_w,
                ch,
                0,
                [255, 255, 255, 255],
                false,
            );
            let rx = left_w + pad;
            let rw = cw.saturating_sub(rx + pad);
            let rh = (ch * 58) / 100;
            let ry = pad * 2;
            draw_magazine_photo_slot(
                &mut canvas,
                cw,
                ch,
                pick(1),
                rx,
                ry,
                rw,
                rh,
                8,
                [255, 255, 255, 255],
                true,
            );
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                rx,
                ry + rh + pad / 2,
                txt_scale,
                title,
                [28, 25, 23, 255],
            );
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                rx,
                ry + rh + pad / 2 + 12 * txt_scale,
                (txt_scale - 1).max(1),
                sub,
                [120, 113, 108, 255],
            );
        }
        _ => {
            // Default: `editorial_cover`
            let mast_h = cw / 9;
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                pad,
                pad,
                txt_scale + 1,
                title,
                [23, 23, 23, 255],
            );
            draw_bitmap_text_line(
                &mut canvas,
                cw,
                ch,
                pad,
                pad + 10 * (txt_scale + 1),
                (txt_scale - 1).max(1),
                sub,
                [115, 115, 115, 255],
            );
            let top_y = pad + mast_h;
            let body_h = ch - top_y - pad;
            let main_w = ((cw - pad * 2 - gap) * 66) / 100;
            let side_w = (cw - pad * 2 - gap).saturating_sub(main_w);
            let side_h = (body_h - gap) / 2;
            draw_magazine_photo_slot(
                &mut canvas,
                cw,
                ch,
                pick(0),
                pad,
                top_y,
                main_w,
                body_h,
                6,
                [255, 255, 255, 255],
                true,
            );
            draw_magazine_photo_slot(
                &mut canvas,
                cw,
                ch,
                pick(1),
                pad + main_w + gap,
                top_y,
                side_w,
                side_h,
                6,
                [255, 255, 255, 255],
                true,
            );
            draw_magazine_photo_slot(
                &mut canvas,
                cw,
                ch,
                pick(2),
                pad + main_w + gap,
                top_y + side_h + gap,
                side_w,
                side_h,
                6,
                [255, 255, 255, 255],
                true,
            );
        }
    }

    RgbaFrame::new(cw, ch, canvas)
}

// =============================================================================
// 3. PSD 8/16-bit Raw & PackBits RLE Per-Layer Channel Decoder & Compositor
// =============================================================================

#[derive(Debug, Clone)]
pub struct PsdDecodedComposite {
    pub frame: RgbaFrame,
    pub doc_width: u32,
    pub doc_height: u32,
    pub layers: Vec<PsdLayerInfo>,
}

struct PsdParsedLayerRecord {
    info: PsdLayerInfo,
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
    blend_key: [u8; 4],
    channels: Vec<(i16, usize)>,
    is_group_divider: bool,
}

struct PsdParsedDocument<'a> {
    is_psb: bool,
    doc_channels: u16,
    doc_width: u32,
    doc_height: u32,
    depth: u16,
    color_mode: u16,
    layers: Vec<PsdParsedLayerRecord>,
    channel_data_offset: usize,
    image_data_offset: usize,
    bytes: &'a [u8],
}

fn psd_be_u16(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn psd_be_i16(b: &[u8], off: usize) -> Option<i16> {
    Some(i16::from_be_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn psd_be_u32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn psd_be_i32(b: &[u8], off: usize) -> Option<i32> {
    Some(i32::from_be_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn psd_be_u64(b: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(off..off + 8)?.try_into().ok()?))
}

fn inspect_psd_extra_blocks(extra: &[u8], fallback_idx: usize) -> (String, bool) {
    let mut is_divider = false;
    let mut name = String::new();
    let Some(mask_len) = psd_be_u32(extra, 0).map(|v| v as usize) else {
        return (format!("图层 {}", fallback_idx + 1), false);
    };
    let Some(after_mask) = 4usize.checked_add(mask_len) else {
        return (format!("图层 {}", fallback_idx + 1), false);
    };
    let Some(blend_len) = psd_be_u32(extra, after_mask).map(|v| v as usize) else {
        return (format!("图层 {}", fallback_idx + 1), false);
    };
    let Some(name_off) = after_mask.checked_add(4).and_then(|v| v.checked_add(blend_len)) else {
        return (format!("图层 {}", fallback_idx + 1), false);
    };
    if name_off < extra.len() {
        let pascal_len = usize::from(extra[name_off]);
        if let Some(name_end) = name_off.checked_add(1).and_then(|v| v.checked_add(pascal_len)) {
            if name_end <= extra.len() {
                name = String::from_utf8_lossy(&extra[name_off + 1..name_end])
                    .trim()
                    .to_string();
            }
        }
        let padded = (1 + pascal_len + 3) & !3;
        if let Some(mut i) = name_off.checked_add(padded) {
            while i + 12 <= extra.len() {
                let sig = &extra[i..i + 4];
                if sig != b"8BIM" && sig != b"8B64" {
                    break;
                }
                let key = &extra[i + 4..i + 8];
                let (block_len, hdr_len) = if sig == b"8B64"
                    && matches!(
                        key,
                        b"LMsk" | b"Lr16" | b"Lr32" | b"Layr" | b"Mt16" | b"Mt32" | b"Mtrn"
                    ) {
                    let Some(bl) = psd_be_u64(extra, i + 8).and_then(|v| usize::try_from(v).ok())
                    else {
                        break;
                    };
                    (bl, 16usize)
                } else {
                    let Some(bl) = psd_be_u32(extra, i + 8).map(|v| v as usize) else {
                        break;
                    };
                    (bl, 12usize)
                };
                let data_start = i + hdr_len;
                let Some(data_end) = data_start.checked_add(block_len) else {
                    break;
                };
                if data_end > extra.len() {
                    break;
                }
                if key == b"luni" && block_len >= 4 {
                    if let Some(char_count) = psd_be_u32(extra, data_start).map(|v| v as usize) {
                        if let Some(utf16_bytes) = char_count.checked_mul(2) {
                            if data_start + 4 + utf16_bytes <= data_end {
                                let mut units = Vec::with_capacity(char_count);
                                for k in 0..char_count {
                                    if let Some(u) = psd_be_u16(extra, data_start + 4 + k * 2)
                                        .filter(|&v| v != 0)
                                    {
                                        units.push(u);
                                    }
                                }
                                let uni = String::from_utf16_lossy(&units).trim().to_string();
                                if !uni.is_empty() {
                                    name = uni;
                                }
                            }
                        }
                    }
                } else if (key == b"lsct" || key == b"lsdk") && block_len >= 4 {
                    if let Some(div_type) = psd_be_u32(extra, data_start) {
                        if matches!(div_type, 1..=3) {
                            is_divider = true;
                        }
                    }
                }
                let padded_blk = (block_len + 1) & !1;
                let Some(next_i) = data_start.checked_add(padded_blk) else {
                    break;
                };
                i = next_i;
            }
        }
    }
    if name.is_empty() {
        name = format!("图层 {}", fallback_idx + 1);
    }
    (name, is_divider)
}

fn parse_psd_document_structure(bytes: &[u8]) -> PlatformResult<PsdParsedDocument<'_>> {
    if bytes.len() < 26 || &bytes[0..4] != b"8BPS" {
        return Err(PlatformError::Image("无效的 PSD 图层文件头".to_string()));
    }
    let version = psd_be_u16(bytes, 4)
        .ok_or_else(|| PlatformError::Image("损坏的 PSD 版本号".to_string()))?;
    if version != 1 && version != 2 {
        return Err(PlatformError::Image("不支持的 PSD 版本格式".to_string()));
    }
    let is_psb = version == 2;
    let doc_channels = psd_be_u16(bytes, 12).unwrap_or(3);
    let doc_height = psd_be_u32(bytes, 14).unwrap_or(0);
    let doc_width = psd_be_u32(bytes, 18).unwrap_or(0);
    let depth = psd_be_u16(bytes, 22).unwrap_or(8);
    let color_mode = psd_be_u16(bytes, 24).unwrap_or(3);

    if doc_width == 0 || doc_height == 0 || doc_width > 30_000 || doc_height > 30_000 {
        return Err(PlatformError::Image("PSD 画布尺寸超出安全范围".to_string()));
    }
    if !matches!(depth, 8 | 16) {
        return Err(PlatformError::Image(format!(
            "当前仅支持 8 位或 16 位通道 PSD 图层解析（当前为 {depth} 位）"
        )));
    }

    let mut cursor = 26usize;
    let color_len = psd_be_u32(bytes, cursor)
        .map(|v| v as usize)
        .ok_or_else(|| PlatformError::Image("PSD 色彩模式段不完整".to_string()))?;
    cursor = cursor
        .checked_add(4)
        .and_then(|v| v.checked_add(color_len))
        .filter(|&v| v <= bytes.len())
        .ok_or_else(|| PlatformError::Image("PSD 色彩模式段越界".to_string()))?;

    let res_len = psd_be_u32(bytes, cursor)
        .map(|v| v as usize)
        .ok_or_else(|| PlatformError::Image("PSD 图像资源段不完整".to_string()))?;
    cursor = cursor
        .checked_add(4)
        .and_then(|v| v.checked_add(res_len))
        .filter(|&v| v <= bytes.len())
        .ok_or_else(|| PlatformError::Image("PSD 图像资源段越界".to_string()))?;

    let (lm_section_len, lm_hdr_bytes) = if is_psb {
        let len = psd_be_u64(bytes, cursor)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| PlatformError::Image("PSB 图层区长度异常".to_string()))?;
        (len, 8usize)
    } else {
        let len = psd_be_u32(bytes, cursor)
            .map(|v| v as usize)
            .ok_or_else(|| PlatformError::Image("PSD 图层区长度异常".to_string()))?;
        (len, 4usize)
    };
    let lm_start = cursor + lm_hdr_bytes;
    let image_data_offset = lm_start.saturating_add(lm_section_len).min(bytes.len());

    if lm_section_len == 0 || lm_start >= bytes.len() {
        return Ok(PsdParsedDocument {
            is_psb,
            doc_channels,
            doc_width,
            doc_height,
            depth,
            color_mode,
            layers: Vec::new(),
            channel_data_offset: lm_start.min(bytes.len()),
            image_data_offset,
            bytes,
        });
    }

    cursor = lm_start;
    let layer_info_len = if is_psb {
        let v = psd_be_u64(bytes, cursor)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        cursor += 8;
        v
    } else {
        let v = psd_be_u32(bytes, cursor).map(|n| n as usize).unwrap_or(0);
        cursor += 4;
        v
    };
    let layer_info_end = cursor.saturating_add(layer_info_len).min(image_data_offset);
    if layer_info_len < 2 || cursor + 2 > layer_info_end {
        return Ok(PsdParsedDocument {
            is_psb,
            doc_channels,
            doc_width,
            doc_height,
            depth,
            color_mode,
            layers: Vec::new(),
            channel_data_offset: cursor.min(bytes.len()),
            image_data_offset,
            bytes,
        });
    }

    let raw_count = psd_be_i16(bytes, cursor).unwrap_or(0);
    cursor += 2;
    let layer_count = (raw_count.unsigned_abs() as usize).min(256);
    let chan_entry_bytes = if is_psb { 10usize } else { 6usize };
    let mut layers = Vec::with_capacity(layer_count);

    for idx in 0..layer_count {
        if cursor + 18 > layer_info_end {
            break;
        }
        let top = psd_be_i32(bytes, cursor).unwrap_or(0);
        let left = psd_be_i32(bytes, cursor + 4).unwrap_or(0);
        let bottom = psd_be_i32(bytes, cursor + 8).unwrap_or(0);
        let right = psd_be_i32(bytes, cursor + 12).unwrap_or(0);
        let num_ch = usize::from(psd_be_u16(bytes, cursor + 16).unwrap_or(0));
        cursor += 18;

        let Some(ch_table_len) = num_ch.checked_mul(chan_entry_bytes) else {
            break;
        };
        if cursor + ch_table_len + 16 > layer_info_end {
            break;
        }
        let mut channels = Vec::with_capacity(num_ch);
        for c in 0..num_ch {
            let entry_off = cursor + c * chan_entry_bytes;
            let ch_id = psd_be_i16(bytes, entry_off).unwrap_or(0);
            let ch_len = if is_psb {
                psd_be_u64(bytes, entry_off + 2)
                    .and_then(|v| usize::try_from(v).ok())
                    .unwrap_or(0)
            } else {
                psd_be_u32(bytes, entry_off + 2).unwrap_or(0) as usize
            };
            channels.push((ch_id, ch_len));
        }
        cursor += ch_table_len;

        let mut blend_key = *b"norm";
        if let Some(bk) = bytes.get(cursor + 4..cursor + 8) {
            blend_key.copy_from_slice(bk);
        }
        let opacity = bytes[cursor + 8];
        let flags = bytes[cursor + 10];
        let visible = (flags & 0x02) == 0;
        let Some(extra_len) = psd_be_u32(bytes, cursor + 12).map(|v| v as usize) else {
            break;
        };
        cursor += 16;
        let Some(extra_end) = cursor.checked_add(extra_len) else {
            break;
        };
        if extra_end > layer_info_end {
            break;
        }

        let (name, is_group_divider) = inspect_psd_extra_blocks(&bytes[cursor..extra_end], idx);
        let width = right.saturating_sub(left).max(0) as u32;
        let height = bottom.saturating_sub(top).max(0) as u32;
        layers.push(PsdParsedLayerRecord {
            info: PsdLayerInfo {
                index: idx,
                name,
                width,
                height,
                opacity,
                visible,
            },
            top,
            left,
            bottom,
            right,
            blend_key,
            channels,
            is_group_divider,
        });
        cursor = extra_end;
    }

    Ok(PsdParsedDocument {
        is_psb,
        doc_channels,
        doc_width,
        doc_height,
        depth,
        color_mode,
        layers,
        channel_data_offset: cursor,
        image_data_offset,
        bytes,
    })
}

fn decode_packbits_rle_bytes(src: &[u8], expected_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0usize;
    while i < src.len() && out.len() < expected_len {
        let header = src[i] as i8;
        i += 1;
        if header >= 0 {
            let count = (header as usize) + 1;
            let avail = count.min(src.len().saturating_sub(i)).min(expected_len - out.len());
            out.extend_from_slice(&src[i..i + avail]);
            i += count;
        } else if header != -128 {
            let count = (-(i32::from(header)) + 1) as usize;
            if i >= src.len() {
                break;
            }
            let val = src[i];
            i += 1;
            let repeat = count.min(expected_len - out.len());
            out.resize(out.len() + repeat, val);
        }
    }
    if out.len() < expected_len {
        out.resize(expected_len, 0);
    }
    out
}

fn downsample_be16_plane_to_u8(raw_bytes: &[u8], pixel_count: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixel_count);
    for pair in raw_bytes.as_chunks::<2>().0.iter().take(pixel_count) {
        let val = u16::from_be_bytes(*pair);
        out.push(((u32::from(val) * 255 + 32767) / 65535) as u8);
    }
    if out.len() < pixel_count {
        out.resize(pixel_count, 0);
    }
    out
}

fn decode_psd_channel_plane_u8(
    slice: &[u8],
    width: u32,
    height: u32,
    depth: u16,
    is_psb: bool,
) -> Option<Vec<u8>> {
    let px_count = (width as usize).checked_mul(height as usize)?;
    if px_count == 0 || slice.len() < 2 {
        return Some(Vec::new());
    }
    let compression = psd_be_u16(slice, 0)?;
    let body = &slice[2..];
    let bytes_per_sample = usize::from(depth / 8).max(1);
    let row_raw_bytes = (width as usize).checked_mul(bytes_per_sample)?;
    let total_raw_bytes = px_count.checked_mul(bytes_per_sample)?;

    match compression {
        0 => {
            // Raw uncompressed channel samples
            let mut raw = Vec::with_capacity(total_raw_bytes);
            let copy_len = body.len().min(total_raw_bytes);
            raw.extend_from_slice(&body[..copy_len]);
            if raw.len() < total_raw_bytes {
                raw.resize(total_raw_bytes, 0);
            }
            if depth == 16 {
                Some(downsample_be16_plane_to_u8(&raw, px_count))
            } else {
                Some(raw)
            }
        }
        1 => {
            // PackBits RLE per scanline prefixed by `height` row byte-counts
            let count_size = if is_psb { 4usize } else { 2usize };
            let table_bytes = (height as usize).checked_mul(count_size)?;
            if body.len() < table_bytes {
                return None;
            }
            let mut rle_cursor = table_bytes;
            let mut raw = Vec::with_capacity(total_raw_bytes);
            for row in 0..(height as usize) {
                let row_comp_len = if is_psb {
                    psd_be_u32(body, row * 4)? as usize
                } else {
                    usize::from(psd_be_u16(body, row * 2)?)
                };
                let end = rle_cursor.saturating_add(row_comp_len).min(body.len());
                let decoded_row =
                    decode_packbits_rle_bytes(&body[rle_cursor..end], row_raw_bytes);
                raw.extend_from_slice(&decoded_row);
                rle_cursor = end;
            }
            if depth == 16 {
                Some(downsample_be16_plane_to_u8(&raw, px_count))
            } else {
                Some(raw)
            }
        }
        _ => None,
    }
}

fn assemble_psd_layer_rgba(
    doc: &PsdParsedDocument<'_>,
    layer: &PsdParsedLayerRecord,
    layer_channel_slices: &[(i16, &[u8])],
) -> PlatformResult<RgbaFrame> {
    let lw = layer.info.width;
    let lh = layer.info.height;
    if lw == 0 || lh == 0 {
        return RgbaFrame::new(1, 1, vec![0, 0, 0, 0]);
    }
    let px_count = (lw as usize)
        .checked_mul(lh as usize)
        .ok_or_else(|| PlatformError::Image("PSD 图层像素数溢出".to_string()))?;

    let mut ch_0: Option<Vec<u8>> = None;
    let mut ch_1: Option<Vec<u8>> = None;
    let mut ch_2: Option<Vec<u8>> = None;
    let mut ch_3: Option<Vec<u8>> = None;
    let mut ch_alpha: Option<Vec<u8>> = None;

    for &(ch_id, slice) in layer_channel_slices {
        match ch_id {
            0 => ch_0 = decode_psd_channel_plane_u8(slice, lw, lh, doc.depth, doc.is_psb),
            1 => ch_1 = decode_psd_channel_plane_u8(slice, lw, lh, doc.depth, doc.is_psb),
            2 => ch_2 = decode_psd_channel_plane_u8(slice, lw, lh, doc.depth, doc.is_psb),
            3 => ch_3 = decode_psd_channel_plane_u8(slice, lw, lh, doc.depth, doc.is_psb),
            -1 => ch_alpha = decode_psd_channel_plane_u8(slice, lw, lh, doc.depth, doc.is_psb),
            _ => {}
        }
    }

    let mut rgba = vec![0u8; px_count * 4];
    match doc.color_mode {
        1 => {
            // Grayscale
            let gray = ch_0.ok_or_else(|| {
                PlatformError::Image(format!("PSD 图层「{}」缺少灰度通道数据", layer.info.name))
            })?;
            for i in 0..px_count {
                let g = gray[i];
                let a = ch_alpha.as_ref().map_or(255, |al| al[i]);
                let o = i * 4;
                rgba[o] = g;
                rgba[o + 1] = g;
                rgba[o + 2] = g;
                rgba[o + 3] = a;
            }
        }
        4 => {
            // CMYK (Adobe PSD convention: 255 = 0% ink, 0 = 100% ink)
            let c_p = ch_0.ok_or_else(|| PlatformError::Image("PSD 缺少 C 通道".to_string()))?;
            let m_p = ch_1.unwrap_or_else(|| c_p.clone());
            let y_p = ch_2.unwrap_or_else(|| c_p.clone());
            let k_p = ch_3.unwrap_or_else(|| vec![255u8; px_count]);
            for i in 0..px_count {
                let k = u32::from(k_p[i]);
                let r = ((u32::from(c_p[i]) * k + 127) / 255) as u8;
                let g = ((u32::from(m_p[i]) * k + 127) / 255) as u8;
                let b = ((u32::from(y_p[i]) * k + 127) / 255) as u8;
                let a = ch_alpha.as_ref().map_or(255, |al| al[i]);
                let o = i * 4;
                rgba[o] = r;
                rgba[o + 1] = g;
                rgba[o + 2] = b;
                rgba[o + 3] = a;
            }
        }
        _ => {
            // RGB (mode 3) or fallback
            let r_p = ch_0.ok_or_else(|| {
                PlatformError::Image(format!(
                    "PSD 图层「{}」使用 ZIP 预测压缩或无像素数据",
                    layer.info.name
                ))
            })?;
            let g_p = ch_1.unwrap_or_else(|| r_p.clone());
            let b_p = ch_2.unwrap_or_else(|| r_p.clone());
            for i in 0..px_count {
                let a = ch_alpha.as_ref().map_or(255, |al| al[i]);
                let o = i * 4;
                rgba[o] = r_p[i];
                rgba[o + 1] = g_p[i];
                rgba[o + 2] = b_p[i];
                rgba[o + 3] = a;
            }
        }
    }

    RgbaFrame::new(lw, lh, rgba)
}

fn decode_psd_flat_merged_image_section(doc: &PsdParsedDocument<'_>) -> PlatformResult<RgbaFrame> {
    let off = doc.image_data_offset;
    if off + 2 > doc.bytes.len() {
        return Err(PlatformError::Image("PSD 缺少合并图像数据段".to_string()));
    }
    let slice = &doc.bytes[off..];
    let compression = psd_be_u16(slice, 0)
        .ok_or_else(|| PlatformError::Image("PSD 合并图像压缩头无效".to_string()))?;
    let body = &slice[2..];
    let w = doc.doc_width as usize;
    let h = doc.doc_height as usize;
    let px_count = w
        .checked_mul(h)
        .ok_or_else(|| PlatformError::Image("PSD 合并画布溢出".to_string()))?;
    let n_ch = usize::from(doc.doc_channels.clamp(1, 5));
    let bps = usize::from(doc.depth / 8).max(1);
    let plane_raw_bytes = px_count.checked_mul(bps).unwrap_or(0);

    let mut planes: Vec<Vec<u8>> = Vec::with_capacity(n_ch);
    match compression {
        0 => {
            for c in 0..n_ch {
                let start = (c * plane_raw_bytes).min(body.len());
                let end = ((c + 1) * plane_raw_bytes).min(body.len());
                let mut raw = body[start..end].to_vec();
                if raw.len() < plane_raw_bytes {
                    raw.resize(plane_raw_bytes, if c == 3 { 255 } else { 0 });
                }
                if doc.depth == 16 {
                    planes.push(downsample_be16_plane_to_u8(&raw, px_count));
                } else {
                    planes.push(raw);
                }
            }
        }
        1 => {
            let count_size = if doc.is_psb { 4usize } else { 2usize };
            let total_rows = h * n_ch;
            let table_bytes = total_rows * count_size;
            if body.len() < table_bytes {
                return Err(PlatformError::Image("PSD RLE 行表长度不足".to_string()));
            }
            let mut rle_cursor = table_bytes;
            let row_raw_bytes = w * bps;
            for c in 0..n_ch {
                let mut raw = Vec::with_capacity(plane_raw_bytes);
                for r in 0..h {
                    let row_idx = c * h + r;
                    let comp_len = if doc.is_psb {
                        psd_be_u32(body, row_idx * 4).unwrap_or(0) as usize
                    } else {
                        usize::from(psd_be_u16(body, row_idx * 2).unwrap_or(0))
                    };
                    let end = rle_cursor.saturating_add(comp_len).min(body.len());
                    raw.extend_from_slice(&decode_packbits_rle_bytes(
                        &body[rle_cursor..end],
                        row_raw_bytes,
                    ));
                    rle_cursor = end;
                }
                if doc.depth == 16 {
                    planes.push(downsample_be16_plane_to_u8(&raw, px_count));
                } else {
                    planes.push(raw);
                }
            }
        }
        _ => {
            return Err(PlatformError::Image(
                "该 PSD 使用了非标准合并压缩编码".to_string(),
            ))
        }
    }

    let mut rgba = vec![0u8; px_count * 4];
    for i in 0..px_count {
        let o = i * 4;
        if doc.color_mode == 1 {
            let g = planes[0][i];
            let a = if planes.len() >= 2 { planes[1][i] } else { 255 };
            rgba[o..o + 4].copy_from_slice(&[g, g, g, a]);
        } else {
            let r = planes[0][i];
            let g = planes.get(1).map_or(r, |p| p[i]);
            let b = planes.get(2).map_or(r, |p| p[i]);
            let a = planes.get(3).map_or(255, |p| p[i]);
            rgba[o..o + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    RgbaFrame::new(doc.doc_width, doc.doc_height, rgba)
}

#[inline]
fn blend_psd_channel(dst: u8, src: u8, blend_key: &[u8; 4]) -> u8 {
    match blend_key {
        b"mul " => ((u16::from(dst) * u16::from(src) + 127) / 255) as u8,
        b"scrn" => (255 - ((u16::from(255 - dst) * u16::from(255 - src) + 127) / 255)) as u8,
        b"dark" => dst.min(src),
        b"lite" => dst.max(src),
        _ => src,
    }
}

fn collect_psd_layer_channel_slices<'a>(
    doc: &'a PsdParsedDocument<'a>,
) -> Vec<Vec<(i16, &'a [u8])>> {
    let mut all = Vec::with_capacity(doc.layers.len());
    let mut cursor = doc.channel_data_offset;
    for layer in &doc.layers {
        let mut ch_slices = Vec::with_capacity(layer.channels.len());
        for &(ch_id, ch_len) in &layer.channels {
            let end = cursor.saturating_add(ch_len).min(doc.bytes.len());
            if cursor <= end {
                ch_slices.push((ch_id, &doc.bytes[cursor..end]));
            }
            cursor = end;
        }
        all.push(ch_slices);
    }
    all
}

/// Decodes and alpha-over composites selected visible PSD layers (8-bit or 16-bit, Raw or PackBits
/// RLE) onto the document canvas in bottom-to-top order.
pub fn render_psd_layers_bytes_rgba(
    bytes: &[u8],
    visible_indices: Option<&[usize]>,
    max_edge: u32,
) -> PlatformResult<PsdDecodedComposite> {
    let doc = parse_psd_document_structure(bytes)?;
    let safe_max = if max_edge == 0 {
        4096
    } else {
        max_edge.clamp(256, 8192)
    };

    if doc.layers.is_empty() {
        let flat = decode_psd_flat_merged_image_section(&doc)?;
        let scaled = if flat.width > safe_max || flat.height > safe_max {
            let s = f64::from(safe_max) / f64::from(flat.width.max(flat.height));
            let tw = ((f64::from(flat.width) * s).round() as u32).max(1);
            let th = ((f64::from(flat.height) * s).round() as u32).max(1);
            resize_rgba_bilinear_platform(&flat, tw, th)
        } else {
            flat
        };
        return Ok(PsdDecodedComposite {
            frame: scaled,
            doc_width: doc.doc_width,
            doc_height: doc.doc_height,
            layers: Vec::new(),
        });
    }

    let channel_slices = collect_psd_layer_channel_slices(&doc);
    let doc_w = doc.doc_width as usize;
    let doc_h = doc.doc_height as usize;
    let mut canvas = vec![0u8; doc_w * doc_h * 4];
    let mut out_layers = Vec::with_capacity(doc.layers.len());
    let mut decoded_any_layer = false;

    for (idx, layer) in doc.layers.iter().enumerate() {
        let is_vis = match visible_indices {
            Some(list) => list.contains(&idx),
            None => layer.info.visible,
        };
        let mut info = layer.info.clone();
        info.visible = is_vis;
        out_layers.push(info);

        if !is_vis
            || layer.is_group_divider
            || layer.info.opacity == 0
            || layer.info.width == 0
            || layer.info.height == 0
        {
            continue;
        }

        let Ok(layer_frame) = assemble_psd_layer_rgba(&doc, layer, &channel_slices[idx]) else {
            continue;
        };
        decoded_any_layer = true;

        let lw = layer_frame.width as i32;
        let lh = layer_frame.height as i32;
        let x_start = layer.left.max(0);
        let y_start = layer.top.max(0);
        let x_end = layer.right.min(doc.doc_width as i32);
        let y_end = layer.bottom.min(doc.doc_height as i32);
        if x_start >= x_end || y_start >= y_end {
            continue;
        }

        let layer_op = u32::from(layer.info.opacity);
        for dy in y_start..y_end {
            let ly = dy - layer.top;
            if ly < 0 || ly >= lh {
                continue;
            }
            for dx in x_start..x_end {
                let lx = dx - layer.left;
                if lx < 0 || lx >= lw {
                    continue;
                }
                let si = ((ly as usize) * (lw as usize) + (lx as usize)) * 4;
                let spx = &layer_frame.rgba[si..si + 4];
                let sa = (u32::from(spx[3]) * layer_op + 127) / 255;
                if sa == 0 {
                    continue;
                }
                let di = ((dy as usize) * doc_w + (dx as usize)) * 4;
                let da = u32::from(canvas[di + 3]);
                if da == 0 || (sa == 255 && layer.blend_key == *b"norm") {
                    canvas[di] = spx[0];
                    canvas[di + 1] = spx[1];
                    canvas[di + 2] = spx[2];
                    canvas[di + 3] = sa as u8;
                } else {
                    let br = u32::from(blend_psd_channel(canvas[di], spx[0], &layer.blend_key));
                    let bg = u32::from(blend_psd_channel(canvas[di + 1], spx[1], &layer.blend_key));
                    let bb = u32::from(blend_psd_channel(canvas[di + 2], spx[2], &layer.blend_key));

                    // Straight-alpha Porter-Duff Source-Over
                    let inv_sa = 255 - sa;
                    let out_a = sa + (da * inv_sa + 127) / 255;
                    let dst_weight = (da * inv_sa + 127) / 255;
                    if let (Some(cr), Some(cg), Some(cb)) = (
                        (br * sa + u32::from(canvas[di]) * dst_weight + out_a / 2)
                            .checked_div(out_a),
                        (bg * sa + u32::from(canvas[di + 1]) * dst_weight + out_a / 2)
                            .checked_div(out_a),
                        (bb * sa + u32::from(canvas[di + 2]) * dst_weight + out_a / 2)
                            .checked_div(out_a),
                    ) {
                        canvas[di] = cr.min(255) as u8;
                        canvas[di + 1] = cg.min(255) as u8;
                        canvas[di + 2] = cb.min(255) as u8;
                        canvas[di + 3] = out_a.min(255) as u8;
                    }
                }
            }
        }
    }

    // If the user hasn't explicitly hidden all layers (`visible_indices.is_none()`) and no layer
    // had decodable uncompressed/PackBits channels (e.g. ZIP-predicted layer channels), fall back
    // to the PSD merged composite section.
    let base_frame = if !decoded_any_layer && visible_indices.is_none() {
        decode_psd_flat_merged_image_section(&doc)
            .or_else(|_| RgbaFrame::new(doc.doc_width, doc.doc_height, canvas))?
    } else {
        RgbaFrame::new(doc.doc_width, doc.doc_height, canvas)?
    };

    let final_frame = if base_frame.width > safe_max || base_frame.height > safe_max {
        let s = f64::from(safe_max) / f64::from(base_frame.width.max(base_frame.height));
        let tw = ((f64::from(base_frame.width) * s).round() as u32).max(1);
        let th = ((f64::from(base_frame.height) * s).round() as u32).max(1);
        resize_rgba_bilinear_platform(&base_frame, tw, th)
    } else {
        base_frame
    };

    Ok(PsdDecodedComposite {
        frame: final_frame,
        doc_width: doc.doc_width,
        doc_height: doc.doc_height,
        layers: out_layers,
    })
}

/// Renders selected visible layers of a local `.psd` / `.psb` file into a composited `RgbaFrame`.
pub fn render_psd_layers_file_rgba(
    path: &Path,
    visible_indices: Option<&[usize]>,
    max_edge: u32,
) -> PlatformResult<PsdDecodedComposite> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Storage(format!("无法读取 PSD 文件信息: {e}")))?;
    if meta.len() > MAX_PRO_LONGTAIL_BYTES {
        return Err(PlatformError::Image("PSD 文件超过 128 MB 安全上限".to_string()));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Storage(format!("读取 PSD 文件失败: {e}")))?;
    render_psd_layers_bytes_rgba(&bytes, visible_indices, max_edge)
}

/// Extracts a single PSD layer by `layer_index` as an unclipped transparent `RgbaFrame`.
pub fn extract_psd_single_layer_bytes_rgba(
    bytes: &[u8],
    layer_index: usize,
) -> PlatformResult<(RgbaFrame, PsdLayerInfo)> {
    let doc = parse_psd_document_structure(bytes)?;
    let Some(layer) = doc.layers.get(layer_index) else {
        return Err(PlatformError::Image(format!(
            "PSD 文件中不存在索引为 {} 的图层（共 {} 层）",
            layer_index + 1,
            doc.layers.len()
        )));
    };
    if layer.is_group_divider || layer.info.width == 0 || layer.info.height == 0 {
        return Err(PlatformError::Image(format!(
            "图层「{}」为空白分组或零像素辅助层，无可导出的图像内容",
            layer.info.name
        )));
    }
    let channel_slices = collect_psd_layer_channel_slices(&doc);
    let mut frame = assemble_psd_layer_rgba(&doc, layer, &channel_slices[layer_index])?;
    if layer.info.opacity < 255 {
        let op = u16::from(layer.info.opacity);
        for px in frame.rgba.as_chunks_mut::<4>().0 {
            px[3] = ((u16::from(px[3]) * op + 127) / 255) as u8;
        }
    }
    Ok((frame, layer.info.clone()))
}

/// Exports a single layer from a `.psd` / `.psb` file as a lossless transparent PNG.
pub fn export_psd_layer_png_file(
    path: &Path,
    layer_index: usize,
    target_png_path: &Path,
) -> PlatformResult<(PsdLayerInfo, u32, u32, u64)> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Storage(format!("无法读取 PSD 文件信息: {e}")))?;
    if meta.len() > MAX_PRO_LONGTAIL_BYTES {
        return Err(PlatformError::Image("PSD 文件超过 128 MB 安全上限".to_string()));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Storage(format!("读取 PSD 文件失败: {e}")))?;
    let (frame, info) = extract_psd_single_layer_bytes_rgba(&bytes, layer_index)?;
    let png_bytes = encode_photo_bytes(&frame, PhotoExportFormat::Png, 95)?;
    if let Some(parent) = target_png_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| PlatformError::Storage(format!("创建目标目录失败: {e}")))?;
        }
    }
    let written = png_bytes.len() as u64;
    fs::write(target_png_path, png_bytes)
        .map_err(|e| PlatformError::Storage(format!("保存单图层 PNG 失败: {e}")))?;
    Ok((info, frame.width, frame.height, written))
}

// =============================================================================
// 4. OpenEXR (`\x76\x2f\x31\x01`) Scanline Half/Float32 Reinhard HDR Decoder
// =============================================================================

#[derive(Debug, Clone)]
struct ExrChannelSpec {
    name: String,
    pixel_type: i32, // 0 = UINT, 1 = HALF (f16), 2 = FLOAT (f32)
}

pub(crate) struct ExrLinearPlanes {
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
    pub a: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[inline]
fn ieee_f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x03FF);
    let f_bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            // Subnormal half-float
            let mut m = mant;
            let mut e = 127u32 - 14;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03FF;
            sign | (e << 23) | (m << 13)
        }
    } else if exp == 31 {
        if mant == 0 {
            sign | 0x7F80_0000
        } else {
            sign | 0x7FC0_0000
        }
    } else {
        sign | ((exp + 127 - 15) << 23) | (mant << 13)
    };
    f32::from_bits(f_bits)
}

fn read_exr_cstring<'a>(bytes: &'a [u8], cursor: &mut usize) -> Option<&'a str> {
    let start = *cursor;
    let nul_rel = bytes.get(start..)?.iter().position(|&b| b == 0)?;
    if nul_rel > 256 {
        return None;
    }
    *cursor = start + nul_rel + 1;
    std::str::from_utf8(&bytes[start..start + nul_rel]).ok()
}

/// Decompresses an OpenEXR `RLE_COMPRESSION` (`compression == 1`) scanline block:
/// 1) OpenEXR signed run-length decode (`count < 0` => `-count` literal bytes; `count >= 0` => `count + 1` run)
/// 2) Offset-128 delta predictor reconstruction (`t[i] = t[i] + t[i - 1] - 128`)
/// 3) Even/odd split byte interleave reconstruction
fn decompress_openexr_rle_block(packed: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    let mut tmp = Vec::with_capacity(expected_len);
    let mut i = 0usize;
    while i < packed.len() && tmp.len() < expected_len {
        let count = packed[i] as i8;
        i += 1;
        if count < 0 {
            let lit = (-i32::from(count)) as usize;
            if i + lit > packed.len() || tmp.len() + lit > expected_len {
                return None;
            }
            tmp.extend_from_slice(&packed[i..i + lit]);
            i += lit;
        } else {
            let run = (count as usize) + 1;
            let val = *packed.get(i)?;
            i += 1;
            if tmp.len() + run > expected_len {
                return None;
            }
            tmp.resize(tmp.len() + run, val);
        }
    }
    if tmp.len() != expected_len {
        return None;
    }

    // Step 2: Predictor reconstruction
    for idx in 1..tmp.len() {
        tmp[idx] = tmp[idx].wrapping_add(tmp[idx - 1]).wrapping_sub(128);
    }

    // Step 3: Even / odd byte interleave reconstruction
    let mut out = vec![0u8; expected_len];
    let half = expected_len.div_ceil(2);
    let (first_half, second_half) = tmp.split_at(half);
    for (k, &b) in first_half.iter().enumerate() {
        out[k * 2] = b;
    }
    for (k, &b) in second_half.iter().enumerate() {
        out[k * 2 + 1] = b;
    }
    Some(out)
}

pub(crate) fn decode_openexr_linear_planes(bytes: &[u8]) -> PlatformResult<ExrLinearPlanes> {
    if bytes.len() < 32 || bytes[0..4] != [0x76, 0x2F, 0x31, 0x01] {
        return Err(PlatformError::Image("无效的 OpenEXR 图像文件头".to_string()));
    }
    let ver_flags = u32::from_le_bytes(bytes[4..8].try_into().unwrap_or([0; 4]));
    let version = ver_flags & 0xFF;
    if version != 2 {
        return Err(PlatformError::Image(format!(
            "不支持的 OpenEXR 版本 ({version})"
        )));
    }
    if (ver_flags & 0x200) != 0 {
        let tiled = crate::photo_v17_pro::decode_openexr_v17_linear_planes(bytes)?;
        return Ok(ExrLinearPlanes {
            r: tiled.r,
            g: tiled.g,
            b: tiled.b,
            a: tiled.a,
            width: tiled.width,
            height: tiled.height,
        });
    }

    let mut cursor = 8usize;
    let mut channels: Vec<ExrChannelSpec> = Vec::new();
    let mut compression: u8 = 0;
    let mut data_window: Option<(i32, i32, i32, i32)> = None;

    loop {
        if cursor >= bytes.len() {
            return Err(PlatformError::Image("OpenEXR 属性头未正常闭合".to_string()));
        }
        if bytes[cursor] == 0 {
            cursor += 1;
            break;
        }
        let attr_name = read_exr_cstring(bytes, &mut cursor)
            .ok_or_else(|| PlatformError::Image("OpenEXR 属性名称损坏".to_string()))?;
        let _attr_type = read_exr_cstring(bytes, &mut cursor)
            .ok_or_else(|| PlatformError::Image("OpenEXR 属性类型损坏".to_string()))?;
        let attr_size_i32 = i32::from_le_bytes(
            bytes
                .get(cursor..cursor + 4)
                .and_then(|s| s.try_into().ok())
                .ok_or_else(|| PlatformError::Image("OpenEXR 属性长度损坏".to_string()))?,
        );
        cursor += 4;
        if attr_size_i32 < 0 {
            return Err(PlatformError::Image("OpenEXR 属性长度为负数".to_string()));
        }
        let attr_size = attr_size_i32 as usize;
        let val_end = cursor
            .checked_add(attr_size)
            .filter(|&e| e <= bytes.len())
            .ok_or_else(|| PlatformError::Image("OpenEXR 属性数据越界".to_string()))?;
        let val = &bytes[cursor..val_end];
        cursor = val_end;

        match attr_name {
            "compression" if !val.is_empty() => {
                compression = val[0];
            }
            "dataWindow" if val.len() == 16 => {
                let x_min = i32::from_le_bytes(val[0..4].try_into().unwrap_or([0; 4]));
                let y_min = i32::from_le_bytes(val[4..8].try_into().unwrap_or([0; 4]));
                let x_max = i32::from_le_bytes(val[8..12].try_into().unwrap_or([0; 4]));
                let y_max = i32::from_le_bytes(val[12..16].try_into().unwrap_or([0; 4]));
                data_window = Some((x_min, y_min, x_max, y_max));
            }
            "channels" => {
                let mut cc = 0usize;
                while cc < val.len() && val[cc] != 0 {
                    let Some(ch_name) = read_exr_cstring(val, &mut cc) else {
                        break;
                    };
                    if cc + 16 > val.len() {
                        break;
                    }
                    let ptype = i32::from_le_bytes(val[cc..cc + 4].try_into().unwrap_or([0; 4]));
                    cc += 16;
                    channels.push(ExrChannelSpec {
                        name: ch_name.to_string(),
                        pixel_type: ptype,
                    });
                }
            }
            _ => {}
        }
    }

    if !matches!(compression, 0 | 1) {
        let v17 = crate::photo_v17_pro::decode_openexr_v17_linear_planes(bytes)?;
        return Ok(ExrLinearPlanes {
            r: v17.r,
            g: v17.g,
            b: v17.b,
            a: v17.a,
            width: v17.width,
            height: v17.height,
        });
    }
    let Some((x_min, y_min, x_max, y_max)) = data_window else {
        return Err(PlatformError::Image("OpenEXR 缺少 dataWindow 尺寸".to_string()));
    };
    if x_max < x_min || y_max < y_min {
        return Err(PlatformError::Image("OpenEXR dataWindow 范围无效".to_string()));
    }
    let width = u32::try_from(i64::from(x_max) - i64::from(x_min) + 1)
        .ok()
        .filter(|&w| (1..=16_384).contains(&w))
        .ok_or_else(|| PlatformError::Image("OpenEXR 图像宽度超出范围".to_string()))?;
    let height = u32::try_from(i64::from(y_max) - i64::from(y_min) + 1)
        .ok()
        .filter(|&h| (1..=16_384).contains(&h))
        .ok_or_else(|| PlatformError::Image("OpenEXR 图像高度超出范围".to_string()))?;
    if channels.is_empty() {
        return Err(PlatformError::Image("OpenEXR 未声明像素通道".to_string()));
    }

    let w_us = width as usize;
    let h_us = height as usize;
    let px_total = w_us
        .checked_mul(h_us)
        .ok_or_else(|| PlatformError::Image("OpenEXR 像素总数溢出".to_string()))?;

    let mut scanline_uncomp_bytes = 0usize;
    for ch in &channels {
        let bps = match ch.pixel_type {
            1 => 2usize,
            0 | 2 => 4usize,
            _ => return Err(PlatformError::Image("OpenEXR 包含未知通道位宽".to_string())),
        };
        scanline_uncomp_bytes = scanline_uncomp_bytes.saturating_add(w_us * bps);
    }

    // Offset table: `height` u64 LE chunk pointers (1 scanline per block for compression 0 and 1)
    let offset_table_bytes = h_us
        .checked_mul(8)
        .ok_or_else(|| PlatformError::Image("OpenEXR 偏移表溢出".to_string()))?;
    if cursor + offset_table_bytes > bytes.len() {
        return Err(PlatformError::Image("OpenEXR 扫描线偏移表不完整".to_string()));
    }

    let mut r_plane = vec![0.0f32; px_total];
    let mut g_plane = vec![0.0f32; px_total];
    let mut b_plane = vec![0.0f32; px_total];
    let mut y_plane: Option<Vec<f32>> = channels
        .iter()
        .any(|c| c.name.eq_ignore_ascii_case("Y"))
        .then(|| vec![0.0f32; px_total]);
    let mut a_plane = vec![255u8; px_total];

    for line_idx in 0..h_us {
        let ptr_off = cursor + line_idx * 8;
        let chunk_off = usize::try_from(u64::from_le_bytes(
            bytes[ptr_off..ptr_off + 8].try_into().unwrap_or([0; 8]),
        ))
        .unwrap_or(usize::MAX);
        if chunk_off.saturating_add(8) > bytes.len() {
            continue;
        }
        let y_coord = i32::from_le_bytes(
            bytes[chunk_off..chunk_off + 4]
                .try_into()
                .unwrap_or([0; 4]),
        );
        let packed_size_i32 = i32::from_le_bytes(
            bytes[chunk_off + 4..chunk_off + 8]
                .try_into()
                .unwrap_or([0; 4]),
        );
        if packed_size_i32 < 0 {
            continue;
        }
        let packed_size = packed_size_i32 as usize;
        let data_start = chunk_off + 8;
        let Some(data_end) = data_start.checked_add(packed_size).filter(|&e| e <= bytes.len())
        else {
            continue;
        };
        let packed_slice = &bytes[data_start..data_end];

        let row_idx = usize::try_from(i64::from(y_coord) - i64::from(y_min))
            .ok()
            .filter(|&r| r < h_us)
            .unwrap_or(line_idx);

        let raw_line: Vec<u8> = if compression == 1 && packed_size < scanline_uncomp_bytes {
            decompress_openexr_rle_block(packed_slice, scanline_uncomp_bytes)
                .ok_or_else(|| PlatformError::Image("OpenEXR RLE 扫描线解压失败".to_string()))?
        } else if packed_slice.len() >= scanline_uncomp_bytes {
            packed_slice[..scanline_uncomp_bytes].to_vec()
        } else {
            continue;
        };

        let mut ch_off = 0usize;
        let row_base = row_idx * w_us;
        for ch in &channels {
            let bps = if ch.pixel_type == 1 { 2usize } else { 4usize };
            let ch_bytes = w_us * bps;
            if ch_off + ch_bytes > raw_line.len() {
                break;
            }
            let ch_slice = &raw_line[ch_off..ch_off + ch_bytes];
            ch_off += ch_bytes;

            let upper = ch.name.to_ascii_uppercase();
            let read_sample = |x: usize| -> f32 {
                let v = match ch.pixel_type {
                    1 => {
                        let bits =
                            u16::from_le_bytes([ch_slice[x * 2], ch_slice[x * 2 + 1]]);
                        ieee_f16_to_f32(bits)
                    }
                    2 => f32::from_le_bytes([
                        ch_slice[x * 4],
                        ch_slice[x * 4 + 1],
                        ch_slice[x * 4 + 2],
                        ch_slice[x * 4 + 3],
                    ]),
                    _ => {
                        let u = u32::from_le_bytes([
                            ch_slice[x * 4],
                            ch_slice[x * 4 + 1],
                            ch_slice[x * 4 + 2],
                            ch_slice[x * 4 + 3],
                        ]);
                        (u as f32) / (u32::MAX as f32)
                    }
                };
                if v.is_finite() {
                    v.max(0.0)
                } else {
                    0.0
                }
            };

            match upper.as_str() {
                "R" | "RED" => {
                    for x in 0..w_us {
                        r_plane[row_base + x] = read_sample(x);
                    }
                }
                "G" | "GREEN" => {
                    for x in 0..w_us {
                        g_plane[row_base + x] = read_sample(x);
                    }
                }
                "B" | "BLUE" => {
                    for x in 0..w_us {
                        b_plane[row_base + x] = read_sample(x);
                    }
                }
                "Y" => {
                    if let Some(ref mut yp) = y_plane {
                        for x in 0..w_us {
                            yp[row_base + x] = read_sample(x);
                        }
                    }
                }
                "A" | "ALPHA" => {
                    for x in 0..w_us {
                        a_plane[row_base + x] =
                            (read_sample(x).clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
                _ => {}
            }
        }
    }

    let has_rgb = channels.iter().any(|c| {
        matches!(
            c.name.to_ascii_uppercase().as_str(),
            "R" | "RED" | "G" | "GREEN" | "B" | "BLUE"
        )
    });
    if !has_rgb {
        if let Some(yp) = y_plane {
            r_plane.clone_from(&yp);
            g_plane.clone_from(&yp);
            b_plane = yp;
        }
    }

    Ok(ExrLinearPlanes {
        r: r_plane,
        g: g_plane,
        b: b_plane,
        a: a_plane,
        width,
        height,
    })
}

/// Decodes uncompressed (`compression=0`) and RLE (`compression=1`) scanline OpenEXR half-float
/// or float32 HDR buffers into sRGB RGBA8 via Reinhard luminance-preserving tone mapping.
pub fn decode_openexr_bytes_rgba(bytes: &[u8], max_dim: u32) -> PlatformResult<RgbaFrame> {
    let planes = decode_openexr_linear_planes(bytes)?;
    let n = (planes.width as usize) * (planes.height as usize);
    let mut rgba = vec![0u8; n * 4];

    for i in 0..n {
        // Reinhard tone operator `v / (1 + v)` per channel with subtle highlight rolloff
        let mr = planes.r[i] / (1.0 + planes.r[i]);
        let mg = planes.g[i] / (1.0 + planes.g[i]);
        let mb = planes.b[i] / (1.0 + planes.b[i]);
        let o = i * 4;
        rgba[o] = linear_to_srgb_u8_internal(mr);
        rgba[o + 1] = linear_to_srgb_u8_internal(mg);
        rgba[o + 2] = linear_to_srgb_u8_internal(mb);
        rgba[o + 3] = planes.a[i];
    }

    let base = RgbaFrame::new(planes.width, planes.height, rgba)?;
    let safe_max = max_dim.max(256);
    if base.width > safe_max || base.height > safe_max {
        let s = f64::from(safe_max) / f64::from(base.width.max(base.height));
        let tw = ((f64::from(base.width) * s).round() as u32).max(1);
        let th = ((f64::from(base.height) * s).round() as u32).max(1);
        Ok(resize_rgba_bilinear_platform(&base, tw, th))
    } else {
        Ok(base)
    }
}

// =============================================================================
// 5. CorelDRAW `.cdr` Preview Extractor & Universal Long-Tail Pro Decoder
// =============================================================================

fn extract_riff_disp_dib(bytes: &[u8]) -> Option<RgbaFrame> {
    if bytes.len() < 20 || &bytes[0..4] != b"RIFF" {
        return None;
    }
    let mut i = 12usize;
    while i + 8 <= bytes.len() {
        let tag = &bytes[i..i + 4];
        let chunk_len =
            u32::from_le_bytes(bytes[i + 4..i + 8].try_into().ok()?) as usize;
        let data_start = i + 8;
        let data_end = data_start.saturating_add(chunk_len).min(bytes.len());
        if tag == b"LIST" && data_start + 4 <= data_end {
            // Descend into RIFF LIST sub-chunks
            i = data_start + 4;
            continue;
        }
        if tag == b"DISP" && data_end > data_start + 4 {
            let payload = &bytes[data_start..data_end];
            // RIFF DISP chunk begins with a 4-byte clipboard format code (e.g. CF_DIB = 8)
            for skip in [4usize, 0usize, 8usize] {
                if payload.len() > skip + 40 {
                    if let Some(frame) = decode_dwg_bmp_or_dib_internal(&payload[skip..]) {
                        return Some(frame);
                    }
                }
            }
        }
        i = data_end.saturating_add(chunk_len & 1);
    }
    None
}

/// Extracts high-resolution preview imagery from CorelDRAW `.cdr` files (both modern ZIP-based
/// `previews/thumbnail.png` / `previews/page*.png` containers and legacy RIFF `DISP` DIB chunks).
pub fn extract_cdr_preview_bytes_rgba(bytes: &[u8], max_dim: u32) -> PlatformResult<RgbaFrame> {
    let safe_max = max_dim.max(256);
    let scale_down = |frame: RgbaFrame| -> RgbaFrame {
        if frame.width > safe_max || frame.height > safe_max {
            let s = f64::from(safe_max) / f64::from(frame.width.max(frame.height));
            let tw = ((f64::from(frame.width) * s).round() as u32).max(1);
            let th = ((f64::from(frame.height) * s).round() as u32).max(1);
            resize_rgba_bilinear_platform(&frame, tw, th)
        } else {
            frame
        }
    };

    // 1. Modern ZIP-based CorelDRAW X4+ `.cdr` (`previews/thumbnail.png`, `previews/page1.png`, etc.)
    if bytes.starts_with(b"PK\x03\x04") {
        if let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes)) {
            let mut best_frame: Option<RgbaFrame> = None;
            let mut best_area = 0u64;
            for idx in 0..zip.len().min(512) {
                let Ok(zf) = zip.by_index(idx) else {
                    continue;
                };
                if zf.is_dir() || zf.size() > 32 * 1024 * 1024 {
                    continue;
                }
                let lower = zf.name().replace('\\', "/").to_ascii_lowercase();
                let is_preview_candidate = (lower.contains("preview")
                    || lower.contains("thumb"))
                    && (lower.ends_with(".png")
                        || lower.ends_with(".bmp")
                        || lower.ends_with(".jpg")
                        || lower.ends_with(".jpeg"));
                if !is_preview_candidate {
                    continue;
                }
                let mut buf = Vec::with_capacity((zf.size() as usize).min(4 * 1024 * 1024));
                if zf.take(32 * 1024 * 1024).read_to_end(&mut buf).is_ok() {
                    if let Ok(img) = image::load_from_memory(&buf) {
                        let rgba = img.to_rgba8();
                        let area = u64::from(rgba.width()) * u64::from(rgba.height());
                        if area > best_area {
                            if let Ok(frame) =
                                RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())
                            {
                                best_area = area;
                                best_frame = Some(frame);
                            }
                        }
                    }
                }
            }
            if let Some(found) = best_frame {
                return Ok(scale_down(found));
            }
        }
    }

    // 2. Legacy RIFF `CDR*` container `DISP` BITMAPINFOHEADER DIB chunk
    if let Some(disp_frame) = extract_riff_disp_dib(bytes) {
        return Ok(scale_down(disp_frame));
    }

    // 3. Embedded PNG / BMP / JPEG stream signature scan fallback
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if let Some(pos) = bytes.windows(PNG_SIG.len()).position(|w| w == PNG_SIG) {
        if let Ok(img) = image::load_from_memory_with_format(&bytes[pos..], ImageFormat::Png) {
            let rgba = img.to_rgba8();
            if let Ok(frame) = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()) {
                return Ok(scale_down(frame));
            }
        }
    }
    if let Ok(eps_like) = extract_eps_or_ai_preview_bytes(bytes) {
        return Ok(scale_down(eps_like));
    }

    Err(PlatformError::Image(
        "该 CorelDRAW (.cdr) 文件未包含可提取的内嵌预览缩略图".to_string(),
    ))
}

fn is_jpeg_xl_magic(bytes: &[u8]) -> bool {
    // Naked codestream `FF 0A` or ISO-BMFF JXL container `00 00 00 0C 4A 58 4C 20 0D 0A 87 0A`
    bytes.starts_with(&[0xFF, 0x0A])
        || bytes.starts_with(&[
            0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
        ])
        || (bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && &bytes[8..12] == b"jxl ")
}

fn looks_like_tga_bytes(bytes: &[u8], ext_lower: &str) -> bool {
    matches!(ext_lower, "tga" | "icb" | "vda" | "vst")
        || (bytes.len() >= 26 && bytes[bytes.len() - 18..].starts_with(b"TRUEVISION-XFILE."))
}

#[cfg(target_os = "macos")]
fn decode_via_macos_sips_cli(
    bytes: &[u8],
    ext_lower: &str,
    max_dim: u32,
) -> PlatformResult<(RgbaFrame, u32, u32)> {
    struct TempCleanupGuard(PathBuf, PathBuf);
    impl Drop for TempCleanupGuard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
            let _ = fs::remove_file(&self.1);
        }
    }

    let sips = Path::new("/usr/bin/sips");
    if !sips.is_file() {
        return Err(PlatformError::Image("未找到系统图像转换服务".to_string()));
    }
    let safe_ext = if ext_lower.is_empty()
        || !ext_lower.chars().all(|c| c.is_ascii_alphanumeric())
    {
        "img"
    } else {
        ext_lower
    };
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let tmp_dir = std::env::temp_dir();
    let in_path = tmp_dir.join(format!("pinshot_sips_in_{uid}.{safe_ext}"));
    let out_path = tmp_dir.join(format!("pinshot_sips_out_{uid}.png"));
    let _guard = TempCleanupGuard(in_path.clone(), out_path.clone());

    fs::write(&in_path, bytes)
        .map_err(|e| PlatformError::Storage(format!("写入临时解码缓冲失败: {e}")))?;

    let status = Command::new(sips)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .args([
            "-Z",
            &max_dim.max(256).to_string(),
            "-s",
            "format",
            "png",
        ])
        .arg(&in_path)
        .arg("--out")
        .arg(&out_path)
        .status()
        .map_err(|e| PlatformError::Image(format!("调用系统图像服务失败: {e}")))?;

    if !status.success() || !out_path.is_file() {
        return Err(PlatformError::Image("系统图像编解码器暂不支持该文件".to_string()));
    }
    let png_bytes =
        fs::read(&out_path).map_err(|e| PlatformError::Image(format!("读取转换结果失败: {e}")))?;
    let img = image::load_from_memory_with_format(&png_bytes, ImageFormat::Png)
        .map_err(|e| PlatformError::Image(format!("解析系统转换图像失败: {e}")))?;
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    let frame = RgbaFrame::new(w, h, rgba.into_raw())?;
    Ok((frame, w, h))
}

fn decode_explicit_longtail_image_crate(
    bytes: &[u8],
    ext_lower: &str,
    safe_max: u32,
) -> Option<DecodedPhotoFrame> {
    let explicit_fmt = if looks_like_tga_bytes(bytes, ext_lower) {
        Some((ImageFormat::Tga, "TGA"))
    } else if ext_lower == "dds" || bytes.starts_with(b"DDS ") {
        Some((ImageFormat::Dds, "DDS"))
    } else if ext_lower == "hdr" || bytes.starts_with(b"#?RADIANCE") || bytes.starts_with(b"#?RGBE")
    {
        Some((ImageFormat::Hdr, "HDR"))
    } else if ext_lower == "qoi" || bytes.starts_with(b"qoif") {
        Some((ImageFormat::Qoi, "QOI"))
    } else if matches!(ext_lower, "pnm" | "ppm" | "pgm" | "pbm" | "pam") {
        Some((ImageFormat::Pnm, "PNM"))
    } else if ext_lower == "ff" || bytes.starts_with(b"farbfeld") {
        Some((ImageFormat::Farbfeld, "FF"))
    } else {
        None
    }?;

    let img = image::load_from_memory_with_format(bytes, explicit_fmt.0).ok()?;
    let rgba = img.to_rgba8();
    let base = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()).ok()?;
    let ori = read_exif_orientation(bytes);
    let oriented = apply_exif_orientation(base, ori);
    let (orig_w, orig_h) = (oriented.width, oriented.height);
    let frame = if orig_w > safe_max || orig_h > safe_max {
        let s = f64::from(safe_max) / f64::from(orig_w.max(orig_h));
        let tw = ((f64::from(orig_w) * s).round() as u32).max(1);
        let th = ((f64::from(orig_h) * s).round() as u32).max(1);
        resize_rgba_bilinear_platform(&oriented, tw, th)
    } else {
        oriented
    };
    Some(DecodedPhotoFrame {
        frame,
        original_width: orig_w,
        original_height: orig_h,
        format_label: explicit_fmt.1.to_string(),
        exif_orientation: ori,
    })
}

/// Deep universal decoder handling PSD/PSB layers, OpenEXR half/float32 scanlines, CorelDRAW `.cdr`,
/// Bayer CFA RAW (`.dng`/`.cr2`/`.nef`/`.arw`), `.tga`/`.dds`/`.hdr`/`.qoi`/`.pnm`, CAD `.dwg`/`.dxf`,
/// `.eps`/`.ai`, and OS-native WIC / ImageIO / `sips` fallback for `.heic`, `.avif`, and `.jxl`.
pub fn decode_photo_pro_universal_bytes(
    bytes: &[u8],
    ext_hint: Option<&str>,
    max_dim: u32,
) -> PlatformResult<DecodedPhotoFrame> {
    if bytes.is_empty() {
        return Err(PlatformError::Image("图片文件为空，无法解码".to_string()));
    }
    let safe_max = max_dim.max(256);
    let ext_lower = ext_hint
        .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
        .unwrap_or_default();

    // 1. OpenEXR (`\x76\x2f\x31\x01`) pure-Rust scanline half/float32 Reinhard tone-mapped decoder
    if ext_lower == "exr" || bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01]) {
        if let Ok(frame) = decode_openexr_bytes_rgba(bytes, safe_max) {
            let (w, h) = (frame.width, frame.height);
            return Ok(DecodedPhotoFrame {
                frame,
                original_width: w,
                original_height: h,
                format_label: "EXR".to_string(),
                exif_orientation: 1,
            });
        }
        if let Ok((frame, ow, oh)) = crate::decode_image_bytes_native_os(bytes, safe_max) {
            return Ok(DecodedPhotoFrame {
                frame,
                original_width: ow,
                original_height: oh,
                format_label: "EXR".to_string(),
                exif_orientation: 1,
            });
        }
    }

    // 2. CorelDRAW `.cdr` preview extractor (ZIP `previews/thumbnail.png` + RIFF `DISP` DIB)
    if ext_lower == "cdr" || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..11] == b"CDR")
    {
        let frame = extract_cdr_preview_bytes_rgba(bytes, safe_max)?;
        let (w, h) = (frame.width, frame.height);
        return Ok(DecodedPhotoFrame {
            frame,
            original_width: w,
            original_height: h,
            format_label: "CDR".to_string(),
            exif_orientation: 1,
        });
    }

    // 3. Adobe Photoshop `.psd` / `.psb` full 28-blend-mode & CMYK->sRGB compositor
    if matches!(ext_lower.as_str(), "psd" | "psb") || bytes.starts_with(b"8BPS") {
        if let Ok(comp_v17) = crate::photo_v17_pro::render_psd_layers_v17_bytes(bytes, None, safe_max)
        {
            return Ok(DecodedPhotoFrame {
                frame: comp_v17.frame,
                original_width: comp_v17.doc_width,
                original_height: comp_v17.doc_height,
                format_label: if ext_lower == "psb" { "PSB" } else { "PSD" }.to_string(),
                exif_orientation: 1,
            });
        }
        if let Ok(comp) = render_psd_layers_bytes_rgba(bytes, None, safe_max) {
            return Ok(DecodedPhotoFrame {
                frame: comp.frame,
                original_width: comp.doc_width,
                original_height: comp.doc_height,
                format_label: if ext_lower == "psb" { "PSB" } else { "PSD" }.to_string(),
                exif_orientation: 1,
            });
        }
    }

    // 4. CAD `.dxf` / `.dwg` & Design `.eps` / `.ai`
    if ext_lower == "dxf" {
        let text = String::from_utf8_lossy(bytes);
        let frame = render_dxf_str_preview_rgba(&text, safe_max)?;
        let (w, h) = (frame.width, frame.height);
        return Ok(DecodedPhotoFrame {
            frame,
            original_width: w,
            original_height: h,
            format_label: "DXF".to_string(),
            exif_orientation: 1,
        });
    }
    if ext_lower == "dwg" {
        let frame = decode_dwg_preview_bytes_rgba(bytes, safe_max)?;
        let (w, h) = (frame.width, frame.height);
        return Ok(DecodedPhotoFrame {
            frame,
            original_width: w,
            original_height: h,
            format_label: "DWG".to_string(),
            exif_orientation: 1,
        });
    }
    if matches!(ext_lower.as_str(), "eps" | "ai") {
        if let Ok(frame) = extract_eps_or_ai_preview_bytes(bytes) {
            let (ow, oh) = (frame.width, frame.height);
            let scaled = if ow > safe_max || oh > safe_max {
                let s = f64::from(safe_max) / f64::from(ow.max(oh));
                resize_rgba_bilinear_platform(
                    &frame,
                    ((f64::from(ow) * s).round() as u32).max(1),
                    ((f64::from(oh) * s).round() as u32).max(1),
                )
            } else {
                frame
            };
            return Ok(DecodedPhotoFrame {
                frame: scaled,
                original_width: ow,
                original_height: oh,
                format_label: ext_lower.to_ascii_uppercase(),
                exif_orientation: 1,
            });
        }
    }

    // 5. Explicit `.tga` / `.dds` / `.hdr` / `.qoi` / `.pnm` / `.ff` (solves headerless TGA!)
    if let Some(decoded) = decode_explicit_longtail_image_crate(bytes, &ext_lower, safe_max) {
        return Ok(decoded);
    }

    // 5.5 Canon `.cr3` ISO-BMFF & Fujifilm `.raf` / 6x6 X-Trans CFA
    if ext_lower == "cr3" || crate::photo_v17_pro::is_canon_cr3_bytes(bytes) {
        if let Ok(cr3) = crate::photo_v17_pro::decode_canon_cr3_bytes(bytes, safe_max) {
            return Ok(DecodedPhotoFrame {
                frame: cr3.frame,
                original_width: cr3.inspect.sensor_width,
                original_height: cr3.inspect.sensor_height,
                format_label: "CR3".to_string(),
                exif_orientation: 1,
            });
        }
    }
    if ext_lower == "raf"
        || bytes.starts_with(b"FUJIFILMCCD-RAW")
        || ext_lower == "dng"
        || bytes.starts_with(b"II\x2A\x00")
        || bytes.starts_with(b"MM\x00\x2A")
    {
        if let Some((frame, info)) =
            crate::photo_v17_pro::decode_fujifilm_xtrans_or_raf_bytes(bytes, safe_max)
        {
            return Ok(DecodedPhotoFrame {
                frame,
                original_width: info.sensor_width,
                original_height: info.sensor_height,
                format_label: info.format_label,
                exif_orientation: 1,
            });
        }
    }

    // 6. Uncompressed 8/10/12/14/16-bit Bayer CFA TIFF/DNG/CR2/NEF/ARW (`Photometric == 32803`)
    if (bytes.starts_with(b"II\x2A\x00") || bytes.starts_with(b"MM\x00\x2A"))
        && matches!(
            ext_lower.as_str(),
            "dng" | "cr2" | "nef" | "nrw" | "arw" | "pef" | "orf" | "srw" | "tif" | "tiff" | ""
        )
    {
        if let Some((frame, ow, oh)) = decode_bayer_cfa_tiff_rgba(bytes, safe_max) {
            let label = if ext_lower.is_empty() {
                "DNG".to_string()
            } else {
                ext_lower.to_ascii_uppercase()
            };
            return Ok(DecodedPhotoFrame {
                frame,
                original_width: ow,
                original_height: oh,
                format_label: label,
                exif_orientation: 1,
            });
        }
    }

    // 7. `.heic` / `.heif` / `.avif` / `.jxl` via OS-native WIC (Windows) & ImageIO / `sips` (macOS)
    let is_jxl = ext_lower == "jxl" || is_jpeg_xl_magic(bytes);
    let is_heif_avif = matches!(ext_lower.as_str(), "heic" | "heif" | "hif" | "avif")
        || (bytes.len() >= 12
            && &bytes[4..8] == b"ftyp"
            && matches!(
                &bytes[8..12],
                b"heic" | b"heix" | b"hevc" | b"mif1" | b"msf1" | b"avif" | b"avis"
            ));
    if is_jxl || is_heif_avif {
        let fmt_label = if is_jxl {
            "JXL".to_string()
        } else if ext_lower == "avif"
            || (bytes.len() >= 12 && matches!(&bytes[8..12], b"avif" | b"avis"))
        {
            "AVIF".to_string()
        } else {
            "HEIC".to_string()
        };
        if let Ok((frame, ow, oh)) = crate::decode_image_bytes_native_os(bytes, safe_max) {
            return Ok(DecodedPhotoFrame {
                frame,
                original_width: ow,
                original_height: oh,
                format_label: fmt_label,
                exif_orientation: read_exif_orientation(bytes),
            });
        }
        #[cfg(target_os = "macos")]
        {
            let hint = if is_jxl {
                "jxl"
            } else if fmt_label == "AVIF" {
                "avif"
            } else {
                "heic"
            };
            if let Ok((frame, ow, oh)) = decode_via_macos_sips_cli(bytes, hint, safe_max) {
                return Ok(DecodedPhotoFrame {
                    frame,
                    original_width: ow,
                    original_height: oh,
                    format_label: fmt_label,
                    exif_orientation: 1,
                });
            }
        }
        if let Some((frame, ow, oh, fb_label)) =
            crate::photo_v17_pro::decode_heic_avif_jxl_container_fallback(bytes, safe_max)
        {
            return Ok(DecodedPhotoFrame {
                frame,
                original_width: ow,
                original_height: oh,
                format_label: fb_label,
                exif_orientation: read_exif_orientation(bytes),
            });
        }
        let hint_msg = if cfg!(target_os = "windows") {
            "（若为 Windows 系统，请在系统商店安装对应的 HEIF / AV1 / JPEG XL 图像扩展后重试）"
        } else {
            ""
        };
        return Err(PlatformError::Image(format!(
            "当前系统环境暂未安装 {fmt_label} 图像解码组件{hint_msg}"
        )));
    }

    // 8. Standard universal decoder + ICC wide-gamut sRGB chromaticity mapping
    let mut decoded = crate::decode_photo_bytes_universal(bytes, ext_hint, safe_max)?;
    let icc = inspect_icc_color_profile(bytes);
    if icc.is_wide_gamut {
        convert_wide_gamut_to_srgb_rgba(&mut decoded.frame.rgba, &icc.profile_name);
    }
    if decoded.format_label == "IMAGE" && !ext_lower.is_empty() {
        decoded.format_label = ext_lower.to_ascii_uppercase();
    }
    Ok(decoded)
}

/// Decodes any local image or long-tail pro format file (`.cdr`, `.exr`, `.jxl`, `.heic`, `.avif`,
/// `.psd`, `.psb`, `.tga`, `.dds`, `.hdr`, `.dng`, `.cr2`, `.nef`, `.arw`, `.dwg`, `.dxf`, etc.).
pub fn decode_photo_pro_universal_file(
    path: &Path,
    max_dim: u32,
) -> PlatformResult<DecodedPhotoFrame> {
    let meta = fs::metadata(path).map_err(|e| {
        PlatformError::Storage(format!("无法读取图片文件信息 '{}': {e}", path.display()))
    })?;
    if meta.len() > MAX_PRO_LONGTAIL_BYTES {
        return Err(PlatformError::Image(
            "图片文件体积超过 128 MB 安全上限".to_string(),
        ));
    }
    let bytes = fs::read(path).map_err(|e| {
        PlatformError::Storage(format!("读取图片文件 '{}' 失败: {e}", path.display()))
    })?;
    let ext = path.extension().and_then(|e| e.to_str());
    let mut decoded = decode_photo_pro_universal_bytes(&bytes, ext, max_dim)?;
    if decoded.format_label == "IMAGE" {
        decoded.format_label = detect_photo_format_label(&bytes, Some(path));
    }
    Ok(decoded)
}

// =============================================================================
// Unit Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn crc32_ieee(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    /// Builds a valid uncompressed (`method = 0`) PKZIP archive in memory for deterministic tests.
    fn build_store_zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();

        for &(name, data) in entries {
            let local_offset = out.len() as u32;
            let name_bytes = name.as_bytes();
            let crc = crc32_ieee(data);
            let size = data.len() as u32;

            // Local file header (`PK\x03\x04`)
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
            out.extend_from_slice(&0u16.to_le_bytes()); // method 0 = Store
            out.extend_from_slice(&0u16.to_le_bytes()); // mtime
            out.extend_from_slice(&0u16.to_le_bytes()); // mdate
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            // Central directory header (`PK\x01\x02`)
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }

        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);

        // End of Central Directory (`PK\x05\x06`)
        let count = entries.len() as u16;
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn make_solid_frame(w: u32, h: u32, rgba_px: [u8; 4]) -> RgbaFrame {
        RgbaFrame::new(w, h, rgba_px.repeat((w * h) as usize)).expect("solid frame")
    }

    #[test]
    fn archive_cbz_inspector_sorts_naturally_filters_junk_and_streams_entry_decode() {
        let p1 = encode_photo_bytes(
            &make_solid_frame(12, 16, [220, 30, 40, 255]),
            PhotoExportFormat::Png,
            95,
        )
        .unwrap();
        let p2 = encode_photo_bytes(
            &make_solid_frame(12, 16, [30, 200, 80, 255]),
            PhotoExportFormat::Jpeg,
            90,
        )
        .unwrap();

        let zip_bytes = build_store_zip_bytes(&[
            ("__MACOSX/._page1.png", b"junk"),
            ("Chapter 1/page10.jpg", &p2),
            ("Chapter 1/page2.png", &p1),
            ("Chapter 1/notes.txt", b"ignore text"),
            ("../escape.png", &p1),
        ]);

        let tmp = std::env::temp_dir().join(format!(
            "pinshot_cbz_{}.cbz",
            uuid::Uuid::new_v4().simple()
        ));
        fs::write(&tmp, &zip_bytes).unwrap();

        let inspected = inspect_photo_archive(&tmp).expect("inspect cbz");
        assert_eq!(inspected.archive_format, "CBZ");
        assert_eq!(inspected.total_images, 2);
        assert_eq!(inspected.folders, vec!["Chapter 1".to_string()]);
        // Natural sort: page2.png MUST precede page10.jpg!
        assert_eq!(inspected.entries[0].file_name, "page2.png");
        assert_eq!(inspected.entries[0].index, 0);
        assert_eq!(inspected.entries[1].file_name, "page10.jpg");
        assert_eq!(inspected.entries[1].index, 1);

        let decoded0 =
            decode_photo_archive_entry(&tmp, &inspected.entries[0].entry_path, 1024).unwrap();
        assert_eq!((decoded0.width, decoded0.height), (12, 16));
        assert!(decoded0.data_url.starts_with("data:image/"));

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn multi_photo_gif_maker_slicer_and_six_magazine_collages_work() {
        let f_red = make_solid_frame(80, 60, [240, 40, 40, 255]);
        let f_green = make_solid_frame(80, 60, [40, 220, 80, 255]);
        let f_blue = make_solid_frame(80, 60, [40, 90, 240, 255]);

        // 1. Ping-pong 3 frames -> 0, 1, 2, 1 (4 frames total!)
        let gif_out = compose_multi_photo_animated_gif(
            &[f_red.clone(), f_green.clone(), f_blue.clone()],
            &AnimatedGifComposeOptions {
                fps: 10,
                max_edge: 320,
                playback_mode: "pingpong".to_string(),
                fit_mode: "contain".to_string(),
                background_hex: "#0F172A".to_string(),
            },
        )
        .expect("compose pingpong gif");
        assert_eq!(&gif_out.gif_bytes[..6], b"GIF89a");
        assert_eq!(gif_out.frame_count, 4);

        // 2. 3x3 Social Grid Slicer -> 9 square lossless tiles
        let big = make_solid_frame(300, 360, [100, 150, 220, 255]);
        let tiles_9 = slice_image_social_grid_rgba(&big, 3, 3, true).expect("3x3 slice");
        assert_eq!(tiles_9.len(), 9);
        assert_eq!((tiles_9[0].frame.width, tiles_9[0].frame.height), (100, 100));
        assert_eq!(tiles_9[8].index_1based, 9);

        // 3. All 6 Magazine Poster Collage Templates render cleanly
        for tpl in [
            "editorial_cover",
            "polaroid_diary",
            "cinema_triptych",
            "minimal_gallery",
            "travel_grid_6",
            "lookbook_duo",
        ] {
            let poster = compose_magazine_collage_rgba(
                &[f_red.clone(), f_green.clone(), f_blue.clone()],
                &MagazineCollageOptions {
                    template_id: tpl.to_string(),
                    title_text: "SUMMER STORY".to_string(),
                    subtitle_text: "ISSUE 06".to_string(),
                    canvas_width: 800,
                },
            )
            .expect(tpl);
            assert_eq!(poster.width, 800);
            assert!(poster.height >= 600);
        }
    }

    fn encode_packbits_row(raw: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for chunk in raw.chunks(120) {
            out.push((chunk.len() - 1) as u8);
            out.extend_from_slice(chunk);
        }
        out
    }

    fn build_synthetic_two_layer_psd() -> Vec<u8> {
        // 4x4 RGB 8-bit PSD:
        // Layer 0 (bottom, Raw compression=0): full 4x4 opaque Blue [0, 0, 255, 255]
        // Layer 1 (top, PackBits RLE compression=1): 2x2 at (1,1..3,3) opaque Red [255, 0, 0, 255]
        let mut psd = Vec::new();
        psd.extend_from_slice(b"8BPS");
        psd.extend_from_slice(&1u16.to_be_bytes()); // PSD v1
        psd.extend_from_slice(&[0u8; 6]);
        psd.extend_from_slice(&4u16.to_be_bytes()); // channels
        psd.extend_from_slice(&4u32.to_be_bytes()); // height = 4
        psd.extend_from_slice(&4u32.to_be_bytes()); // width = 4
        psd.extend_from_slice(&8u16.to_be_bytes()); // depth = 8
        psd.extend_from_slice(&3u16.to_be_bytes()); // RGB
        psd.extend_from_slice(&0u32.to_be_bytes()); // color mode len
        psd.extend_from_slice(&0u32.to_be_bytes()); // resources len

        // Channel payloads for Layer 0 (4x4 = 16 px, Raw compression=0 -> 2 + 16 = 18 bytes each)
        let make_raw_ch = |val: u8, n: usize| -> Vec<u8> {
            let mut v = vec![0, 0]; // compression = 0
            v.resize(2 + n, val);
            v
        };
        let l0_r = make_raw_ch(0, 16);
        let l0_g = make_raw_ch(0, 16);
        let l0_b = make_raw_ch(255, 16);
        let l0_a = make_raw_ch(255, 16);

        // Channel payloads for Layer 1 (2x2 = 4 px, PackBits RLE compression=1)
        let make_rle_ch = |val: u8| -> Vec<u8> {
            let mut v = vec![0, 1]; // compression = 1
            let row0 = encode_packbits_row(&[val, val]);
            let row1 = encode_packbits_row(&[val, val]);
            v.extend_from_slice(&(row0.len() as u16).to_be_bytes());
            v.extend_from_slice(&(row1.len() as u16).to_be_bytes());
            v.extend_from_slice(&row0);
            v.extend_from_slice(&row1);
            v
        };
        let l1_r = make_rle_ch(255);
        let l1_g = make_rle_ch(0);
        let l1_b = make_rle_ch(0);
        let l1_a = make_rle_ch(255);

        let mut layer_info = Vec::new();
        layer_info.extend_from_slice(&2i16.to_be_bytes()); // 2 layers

        // Layer 0 record
        for b in [0i32, 0, 4, 4] {
            layer_info.extend_from_slice(&b.to_be_bytes());
        }
        layer_info.extend_from_slice(&4u16.to_be_bytes());
        for (cid, ch) in [(0i16, &l0_r), (1, &l0_g), (2, &l0_b), (-1, &l0_a)] {
            layer_info.extend_from_slice(&cid.to_be_bytes());
            layer_info.extend_from_slice(&(ch.len() as u32).to_be_bytes());
        }
        layer_info.extend_from_slice(b"8BIMnorm");
        layer_info.extend_from_slice(&[255, 0, 0, 0]);
        let extra0 = [0, 0, 0, 0, 0, 0, 0, 0, 2, b'B', b'G', 0];
        layer_info.extend_from_slice(&(extra0.len() as u32).to_be_bytes());
        layer_info.extend_from_slice(&extra0);

        // Layer 1 record (bounds top=1, left=1, bottom=3, right=3)
        for b in [1i32, 1, 3, 3] {
            layer_info.extend_from_slice(&b.to_be_bytes());
        }
        layer_info.extend_from_slice(&4u16.to_be_bytes());
        for (cid, ch) in [(0i16, &l1_r), (1, &l1_g), (2, &l1_b), (-1, &l1_a)] {
            layer_info.extend_from_slice(&cid.to_be_bytes());
            layer_info.extend_from_slice(&(ch.len() as u32).to_be_bytes());
        }
        layer_info.extend_from_slice(b"8BIMnorm");
        layer_info.extend_from_slice(&[255, 0, 0, 0]);
        let extra1 = [0, 0, 0, 0, 0, 0, 0, 0, 3, b'T', b'o', b'p'];
        layer_info.extend_from_slice(&(extra1.len() as u32).to_be_bytes());
        layer_info.extend_from_slice(&extra1);

        // Append channel image data sequentially
        for ch in [&l0_r, &l0_g, &l0_b, &l0_a, &l1_r, &l1_g, &l1_b, &l1_a] {
            layer_info.extend_from_slice(ch);
        }
        if (layer_info.len() & 1) == 1 {
            layer_info.push(0);
        }

        let sec_len = (4 + layer_info.len()) as u32;
        psd.extend_from_slice(&sec_len.to_be_bytes());
        psd.extend_from_slice(&(layer_info.len() as u32).to_be_bytes());
        psd.extend_from_slice(&layer_info);
        psd
    }

    #[test]
    fn psd_layer_compositor_toggles_visibility_and_extracts_single_layer() {
        let psd = build_synthetic_two_layer_psd();

        // Both layers visible: center (1,1) is Red, corner (0,0) is Blue
        let both = render_psd_layers_bytes_rgba(&psd, None, 512).expect("composite both");
        assert_eq!((both.doc_width, both.doc_height), (4, 4));
        assert_eq!(&both.frame.rgba[0..4], &[0, 0, 255, 255]);
        let center_off = (4 + 1) * 4;
        assert_eq!(&both.frame.rgba[center_off..center_off + 4], &[255, 0, 0, 255]);

        // Hide top layer (only `[0]` visible): center (1,1) reveals underlying Blue!
        let bg_only =
            render_psd_layers_bytes_rgba(&psd, Some(&[0]), 512).expect("composite bg only");
        assert_eq!(
            &bg_only.frame.rgba[center_off..center_off + 4],
            &[0, 0, 255, 255]
        );

        // Single-layer extract on Layer 1 -> 2x2 tight Red frame
        let (top_layer, info) =
            extract_psd_single_layer_bytes_rgba(&psd, 1).expect("extract layer 1");
        assert_eq!(info.name, "Top");
        assert_eq!((top_layer.width, top_layer.height), (2, 2));
        assert_eq!(&top_layer.rgba[0..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn openexr_cdr_and_headerless_tga_decoders_work_pure_rust() {
        // 1. Build a valid 2x1 HALF-float OpenEXR (`\x76\x2f\x31\x01`, compression=0)
        //    Pixel 0: R=1.0 (0x3C00), G=0.0, B=0.0; Pixel 1: R=0.0, G=2.0 (0x4000), B=0.0
        let mut exr = Vec::new();
        exr.extend_from_slice(&[0x76, 0x2F, 0x31, 0x01]);
        exr.extend_from_slice(&2u32.to_le_bytes()); // version 2, scanline

        // Attribute: channels ("B", "G", "R" HALF=1)
        let mut chlist = Vec::new();
        for cname in ["B\0", "G\0", "R\0"] {
            chlist.extend_from_slice(cname.as_bytes());
            chlist.extend_from_slice(&1i32.to_le_bytes()); // HALF
            chlist.extend_from_slice(&[0, 0, 0, 0]);
            chlist.extend_from_slice(&1i32.to_le_bytes());
            chlist.extend_from_slice(&1i32.to_le_bytes());
        }
        chlist.push(0);
        exr.extend_from_slice(b"channels\0chlist\0");
        exr.extend_from_slice(&(chlist.len() as i32).to_le_bytes());
        exr.extend_from_slice(&chlist);

        // Attribute: compression = 0 (NO_COMPRESSION)
        exr.extend_from_slice(b"compression\0compression\0");
        exr.extend_from_slice(&1i32.to_le_bytes());
        exr.push(0);

        // Attribute: dataWindow (0, 0) .. (1, 0) => 2x1
        exr.extend_from_slice(b"dataWindow\0box2i\0");
        exr.extend_from_slice(&16i32.to_le_bytes());
        for v in [0i32, 0, 1, 0] {
            exr.extend_from_slice(&v.to_le_bytes());
        }
        exr.push(0); // end of header

        let chunk_offset = (exr.len() + 8) as u64;
        exr.extend_from_slice(&chunk_offset.to_le_bytes());
        // Scanline y=0: B=[0, 0], G=[0, 2.0(0x4000)], R=[1.0(0x3C00), 0] -> 12 bytes
        exr.extend_from_slice(&0i32.to_le_bytes());
        exr.extend_from_slice(&12i32.to_le_bytes());
        for h16 in [0x0000u16, 0x0000, 0x0000, 0x4000, 0x3C00, 0x0000] {
            exr.extend_from_slice(&h16.to_le_bytes());
        }

        let exr_decoded =
            decode_photo_pro_universal_bytes(&exr, Some("exr"), 512).expect("decode exr");
        assert_eq!(exr_decoded.format_label, "EXR");
        assert_eq!((exr_decoded.frame.width, exr_decoded.frame.height), (2, 1));
        assert!(exr_decoded.frame.rgba[0] > 170 && exr_decoded.frame.rgba[1] < 20);
        assert!(exr_decoded.frame.rgba[5] > 190 && exr_decoded.frame.rgba[4] < 20);

        // 2. ZIP-based CorelDRAW `.cdr` with `previews/thumbnail.png`
        let thumb_png = encode_photo_bytes(
            &make_solid_frame(6, 4, [25, 160, 230, 255]),
            PhotoExportFormat::Png,
            95,
        )
        .unwrap();
        let cdr_zip = build_store_zip_bytes(&[("previews/thumbnail.png", &thumb_png)]);
        let cdr_decoded =
            decode_photo_pro_universal_bytes(&cdr_zip, Some("cdr"), 512).expect("decode cdr");
        assert_eq!(cdr_decoded.format_label, "CDR");
        assert_eq!((cdr_decoded.frame.width, cdr_decoded.frame.height), (6, 4));

        // 3. Headerless Truevision `.tga` (2x2 uncompressed 32-bit BGRA, top-down descriptor 0x20)
        let mut tga = vec![0u8; 18];
        tga[2] = 2; // uncompressed true-color
        tga[12..14].copy_from_slice(&2u16.to_le_bytes());
        tga[14..16].copy_from_slice(&2u16.to_le_bytes());
        tga[16] = 32; // 32 bpp
        tga[17] = 0x28; // top-left origin + 8 alpha bits
        for _ in 0..4 {
            tga.extend_from_slice(&[30, 120, 240, 255]); // BGRA -> RGB(240, 120, 30)
        }
        let tga_decoded =
            decode_photo_pro_universal_bytes(&tga, Some("tga"), 512).expect("decode tga");
        assert_eq!(tga_decoded.format_label, "TGA");
        assert_eq!((tga_decoded.frame.width, tga_decoded.frame.height), (2, 2));
        assert_eq!(&tga_decoded.frame.rgba[0..4], &[240, 120, 30, 255]);
    }

    #[test]
    fn custom_nxm_grid_smart_long_image_paging_and_tar_epub_reader_v18() {
        // 1. Custom 1x5 horizontal swipe card grid with rounded corners & poster padding
        let wide = make_solid_frame(500, 100, [40, 120, 220, 255]);
        let swipe = slice_image_custom_grid_v18(
            &wide,
            &SocialGridSliceOptionsV18 {
                rows: 1,
                cols: 5,
                square_cells: true,
                corner_radius_px: 12,
                outer_padding_px: 8,
                gap_px: 4,
                background_hex: "#FFFFFF".to_string(),
            },
        )
        .expect("1x5 swipe cards");
        assert_eq!(swipe.len(), 5);
        assert_eq!(swipe[0].frame.width, swipe[0].frame.height);
        // Outer top-left corner pixel is poster background white
        assert_eq!(&swipe[0].frame.rgba[0..4], &[255, 255, 255, 255]);

        // 2. Smart seam-aware Long-Image Auto-Paging Cutter avoids cutting through high-contrast text bands
        let (lw, lh) = (120u32, 360u32);
        let mut tall_rgba = vec![255u8; (lw as usize) * (lh as usize) * 4];
        // Draw dense high-contrast text stripes around y = 150..165, leaving y = 172..182 pure white!
        for y in 150..166u32 {
            for x in 10..110u32 {
                if ((x + y) & 1) == 0 {
                    let o = ((y * lw + x) * 4) as usize;
                    tall_rgba[o..o + 4].copy_from_slice(&[15, 15, 15, 255]);
                }
            }
        }
        let tall_frame = RgbaFrame::new(lw, lh, tall_rgba).unwrap();
        let pages = slice_long_image_smart_pages_v18(
            &tall_frame,
            &SmartLongPageOptionsV18 {
                aspect_preset: "3:4".to_string(), // ideal_h = 160 -> sits right inside noisy band 150..165!
                search_band_pct: 0.12,            // searches 141..179 -> picks blank white seam!
                ..Default::default()
            },
        )
        .expect("smart long paging");
        assert!(pages.len() >= 2);
        let first_cut = pages[0].end_y;
        assert!(
            !(150..=165).contains(&first_cut),
            "expected seam-aware cut to avoid noisy text band 150..=165, got y={first_cut}"
        );

        // 3. Pure-Rust TAR parser roundtrip
        let mut tar = vec![0u8; 1024 + 512];
        let name = b"pages/01.png";
        tar[..name.len()].copy_from_slice(name);
        let size_oct = format!("{:011o}\0", 4);
        tar[124..136].copy_from_slice(size_oct.as_bytes());
        tar[156] = b'0';
        tar[512..516].copy_from_slice(&[0x89, b'P', b'N', b'G']);
        let recs = parse_tar_records_v18(&tar);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].0, "pages/01.png");
        assert_eq!(recs[0].2, 4);
    }
}
