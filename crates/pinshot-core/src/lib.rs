pub mod beautifier;
pub mod clipboard_store;
pub mod doc_scanner;
pub mod doc_v17_deep;
pub mod filename;
pub mod gif_encoder;
pub mod guide_export;
pub mod history_search;
pub mod hotkey_label;
pub mod http_range;
pub mod license;
pub mod media_catalog;
pub mod media_sources;
pub mod ocr_text;
pub mod pdf_export;
pub mod photo_studio_algo;
pub mod pii_redact;
pub mod pin_transform;
pub mod pinyin_initials;
pub mod privacy_vault;
pub mod qr_scan;
pub mod share_page;
pub mod smart_snap;
pub mod sop_stamp;
pub mod split_screen;
pub mod stitch;
pub mod subtitle_study;
pub mod types;
pub mod upload;
pub mod video_studio;
pub mod zh_script;

pub use beautifier::{
    compute_beautify_layout, compute_multi_stitch_layout, extract_edge_dominant_gradient,
    render_beautified_rgba, stitch_rgba_frames, BeautifyLayout, MultiStitchLayout, StitchImageSize,
    StitchPlacement, MAX_OUTPUT_DIMENSION_PX, MAX_OUTPUT_PIXELS,
};
pub use clipboard_store::{
    clamp_clipboard_max_items, classify_clipboard_text, compute_clipboard_rgba_hash,
    compute_clipboard_text_hash, detect_color_hex_from_text, detect_sensitive_clipboard_text,
    expand_snippet_variables, filter_clipboard_entries, is_ignored_clipboard_source,
    make_clipboard_preview, mask_sensitive_clipboard_preview, merge_pdf_broken_lines,
    prune_clipboard_entries, purge_expired_clipboard_entries, sensitive_burn_deadline,
    transform_clipboard_text, upsert_clipboard_entry, CLIPBOARD_PREVIEW_CHARS,
    DEFAULT_CLIPBOARD_MAX_ITEMS, MAX_CLIPBOARD_MAX_ITEMS, MAX_CLIPBOARD_TEXT_CHARS,
    MIN_CLIPBOARD_MAX_ITEMS,
};
pub use filename::{format_export_file_name, sanitize_filename_segment};
pub use gif_encoder::{encode_gif89a, MAX_GIF_OUTPUT_BYTES};
pub use guide_export::{
    escape_html_text, render_operation_guide_html, render_operation_guide_markdown,
    GuideStepRenderInput,
};
pub use history_search::{extract_search_snippet, match_history_item};
pub use hotkey_label::{format_shortcut_for_menu, tray_menu_label};
pub use http_range::{parse_byte_range, parse_byte_range_capped, HttpByteRange, RangeParseError};
pub use license::{
    evaluate_trial_record, is_feature_unlocked, mask_sensitive_id, resolve_entitlement,
    start_new_trial, verify_license_token, LicensePayload, StoredTrialRecord, VerifiedLicense,
    CLOCK_ROLLBACK_TOLERANCE_MS, DEFAULT_LICENSE_PUBLIC_KEY, LICENSE_PREFIX,
};
pub use ocr_text::{clean_cjk_ocr_spaces, score_ocr_blocks_quality};
pub use pdf_export::{
    build_pdf_from_jpegs, compute_pdf_page_geometry, encode_rgba_frames_to_pdf, PdfExportOptions,
    PdfPageGeometry, PdfPageInput, PdfPageSizeMode, A4_HEIGHT_PT, A4_WIDTH_PT, MAX_PDF_PAGES,
};
pub use photo_studio_algo::{
    apply_smart_cutout_rgba, compose_collage_grid_rgba, compute_rgba_dhash, dhash_hamming_distance,
    parse_hex_color_rgb, stamp_rgba_text_watermark, CollageGridOptions, CollageTemplateId,
    SmartCutoutOptions,
};
pub use pii_redact::{detect_pii_in_ocr_blocks, is_valid_cn_id_card, is_valid_luhn_card};
pub use pin_transform::{
    apply_hdr_soft_tone_map_rgba, normalize_quarter_rotation, step_quarter_rotation,
    transform_rgba_pixels,
};
pub use pinyin_initials::{
    cjk_pinyin_initial, extract_pinyin_initials, extract_pinyin_initials_alt,
    pinyin_initials_contain,
};
pub use privacy_vault::PrivacyVaultSession;
pub use qr_scan::{
    decode_qr_from_rgba, deduplicate_qr_items, is_safe_http_url, parse_qr_payload,
    parse_wifi_qr_payload, WifiQrInfo,
};
pub use share_page::{render_branded_share_html, SharePageOptions};
pub use smart_snap::detect_smart_snap_regions;
pub use sop_stamp::{
    render_sop_steps_long_rgba, stamp_sop_click_callout, stamp_sop_step_badge_only,
    SopLongImageStep,
};
pub use split_screen::{
    compute_split_dock_geometry, CompareImageSlot, CompareViewMode, SplitCompareSession,
    SplitDockConfig, SplitDockEdge, SplitDockItem, SplitDockItemKind, SplitDockState,
    COLLAPSED_DOCK_LOGICAL_WIDTH, DEFAULT_SPLIT_DOCK_LOGICAL_WIDTH, MAX_SPLIT_DOCK_LOGICAL_WIDTH,
    MIN_SPLIT_DOCK_LOGICAL_WIDTH,
};
pub use stitch::{
    analyze_scroll_frame, compose_scroll_rgba, ScrollMatchResult, SCROLL_STATUS_BLANK,
    SCROLL_STATUS_MATCHED, SCROLL_STATUS_ROLLED_BACK, SCROLL_STATUS_STATIC,
    SCROLL_STATUS_UNMATCHED,
};
pub use media_catalog::{
    classify_media_asset_kind, classify_playback_strategy, is_audio_extension, is_font_extension,
    is_playable_media_path, is_subtitle_extension, is_video_extension, lowercase_extension,
    mime_type_for_media_extension, parse_media_filename, parse_nfo_xml, MediaAssetKind,
    ParsedMediaFilename, ParsedNfoMetadata, PlaybackStrategy, ScrapedMediaType,
    ALL_AUDIO_EXTENSIONS, ALL_FONT_EXTENSIONS, ALL_SUBTITLE_EXTENSIONS, ALL_VIDEO_EXTENSIONS,
};
pub use media_sources::{
    build_emby_image_url, build_emby_items_url, build_emby_stream_url,
    canonical_media_source_presets, match_sidecar_assets, normalize_smb_unc_path,
    parse_emby_items_json, parse_webdav_propfind_xml, percent_decode_utf8, MediaPosterItem,
    MediaSidecarTrack, MediaSourceConfig, MediaSourceKind, MediaSourcePreset, RemoteDirEntry,
    SidecarMatchResult,
};
pub use subtitle_study::{
    export_bilingual_ass, export_bilingual_lrc, export_bilingual_srt, export_vocab_anki_tsv,
    export_vocab_markdown, lemmatize_english_word, lookup_word_offline, merge_bilingual_cues,
    merge_whisper_chunk_cues, parse_subtitle_text, BilingualSubtitleCue, ParsedSubtitleDocument,
    SubtitleStyleMeta, VocabCardItem, WordLookupResult,
};
pub use types::*;
pub use upload::{
    build_public_asset_url, build_webdav_mkcol_urls, build_webdav_put_url, extract_json_dot_path,
    format_uploaded_link, hmac_sha256, is_pinshot_managed_cache_filename, normalize_object_key,
    sha256_hex, sign_s3_put_request, S3SigV4Input, S3SignedRequest,
};
pub use video_studio::*;
pub use zh_script::{
    needs_chinese_script_conversion, normalize_chinese_script_for_target,
    parse_chinese_script_target, simplified_to_traditional, traditional_to_simplified,
    ChineseScriptTarget,
};
