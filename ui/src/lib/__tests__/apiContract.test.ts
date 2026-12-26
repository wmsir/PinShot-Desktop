import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  frameUrl,
  mediaUrl,
  packBinaryCommandPayload,
  photoRawUrl,
  photoThumbUrl,
  thumbUrl,
} from '../api';
import { formatRgbSample } from '../colorUtils';
import {
  APP_VERSION,
  AUTO_UPGRADE_LIFETIME_YEARS,
  CAPTURE_SIZE_PRESETS,
  CLOUD_NAS_PRESETS,
  COMMERCIAL_PLANS,
  DEFAULT_BEAUTIFY_PRESETS,
  DEFAULT_FREE_PIN_LIMIT,
  DEFAULT_HOTKEYS,
  DEFAULT_LICENSE_SERVER_URL,
  DEFAULT_LIFETIME_PRICE_LABEL,
  DEFAULT_YEARLY_PRICE_LABEL,
  TRIAL_DURATION_DAYS,
  buildPlanCheckoutUrl,
  createDefaultAppSettings,
  createDefaultEntitlementStatus,
  formatDurationMmSs,
  formatEpochDate,
  formatFileSize,
  formatTrialRemainingText,
  previewFilenameTemplate,
} from '../types';

function walkFiles(dir: string, exts: string[]): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      if (entry === '__tests__') continue;
      out.push(...walkFiles(full, exts));
    } else if (exts.some((ext) => entry.endsWith(ext))) {
      out.push(full);
    }
  }
  return out;
}

describe('api.ts contract & UI compliance', () => {
  it('every invoke() command in api.ts exists in src-tauri/src/lib.rs generate_handler![]', () => {
    const apiSrc = [
      '../api.ts',
      '../apiPhotoUltimate.ts',
      '../apiCaptureUltimate.ts',
      '../apiScannerVaultUltimate.ts',
      '../apiPhotoV17.ts',
      '../apiCaptureStudioV17.ts',
      '../apiDocV17.ts',
      '../apiVaultV17.ts',
      '../apiMediaV17.ts',
    ]
      .map((relPath) => readFileSync(resolve(__dirname, relPath), 'utf8'))
      .join('\n');
    const libRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/lib.rs'), 'utf8');

    const invoked = [...apiSrc.matchAll(/invoke(?:<[^>]+>)?\(\s*'([a-z0-9_]+)'/g)].map((m) => m[1]);
    expect(invoked.length).toBeGreaterThanOrEqual(96);

    const handlerStart = libRs.indexOf('tauri::generate_handler![');
    expect(handlerStart).toBeGreaterThan(0);
    const handlerBlock = libRs.slice(handlerStart, libRs.indexOf('])', handlerStart));

    for (const cmd of new Set(invoked)) {
      const pattern = new RegExp(`::${cmd}\\s*,`);
      expect(pattern.test(handlerBlock), `Command "${cmd}" missing from Rust generate_handler![]`).toBe(true);
    }
    expect(invoked).toContain('exit_application');
    expect(invoked).toContain('save_text_file');
    expect(invoked).toContain('extract_video_cover_at');
    expect(invoked).toContain('convert_video_segment_to_gif');
    expect(invoked).toContain('trim_speed_video_with_ffmpeg');
    expect(invoked).toContain('detect_system_ffmpeg');
    expect(invoked).toContain('enable_system_ffmpeg');
    expect(invoked).toContain('rebind_hotkeys');
    expect(invoked).toContain('reset_default_hotkeys');
    expect(invoked).toContain('get_hotkey_statuses');
    expect(invoked).toContain('show_corner_toast');
    // v1.0.3 Commercial Studio commands
    expect(invoked).toContain('list_audio_input_devices');
    expect(invoked).toContain('set_recording_mic_muted');
    expect(invoked).toContain('repeat_last_capture');
    expect(invoked).toContain('export_history_to_pdf');
    expect(invoked).toContain('check_for_updates');
    expect(invoked).toContain('activate_license_online');
    expect(invoked).toContain('deactivate_device_license');
    // v1.0.4 Zero-JSON Binary & Region Fast-Path + Multi-Monitor commands
    expect(apiSrc).not.toContain('Array.from(');
    expect(invoked).toContain('switch_capture_display');
    expect(invoked).toContain('complete_capture_region_action');
    expect(invoked).toContain('complete_capture_action_binary');
    expect(invoked).toContain('run_smart_auto_redact_region');
    expect(invoked).toContain('run_smart_auto_redact_binary');
    expect(invoked).toContain('scan_qr_on_region');
    expect(invoked).toContain('scan_qr_on_binary');
    expect(invoked).toContain('run_ocr_on_binary');
    expect(invoked).toContain('beautify_binary_preview');
    // v1.0.5 Eyedropper Swatch Management
    expect(invoked).toContain('delete_color_swatch');
    // v1.1.0 FWPT Account Binding, Device Unbind & 30-Day Offline Lease
    expect(invoked).toContain('login_fwpt_account');
    expect(invoked).toContain('logout_fwpt_account');
    expect(invoked).toContain('get_fwpt_account_profile');
    expect(invoked).toContain('sync_fwpt_account_license');
    expect(invoked).toContain('claim_license_code_to_account');
    expect(invoked).toContain('unbind_account_device');
    expect(invoked).toContain('heartbeat_refresh_lease');
    // v1.2.0 In-App Guest Checkout, Device Request Code & Auto-Updater
    expect(invoked).toContain('create_in_app_order');
    expect(invoked).toContain('poll_in_app_order_status');
    expect(invoked).toContain('get_device_request_code');
    expect(invoked).toContain('install_app_update');
    // v1.3.0 Phase 2 OCR History Search, BYO Cloud Image Upload & Operation Guide Builder
    expect(invoked).toContain('search_history');
    expect(invoked).toContain('index_history_ocr_batch');
    expect(invoked).toContain('export_operation_guide');
    expect(invoked).toContain('save_image_upload_config');
    expect(invoked).toContain('test_image_upload_config');
    expect(invoked).toContain('upload_history_item');
    expect(invoked).toContain('upload_capture_region');
    expect(invoked).toContain('upload_capture_binary');
    // v1.4.1 Preview Crispness, Native Text Focus, Delayed Capture, History Replay, Pin Nudge & Clipboard Manager
    expect(invoked).toContain('focus_overlay_window');
    expect(invoked).toContain('start_delayed_capture');
    expect(invoked).toContain('load_history_frame_into_overlay');
    expect(invoked).toContain('nudge_pin_position');
    expect(invoked).toContain('list_clipboard_entries');
    expect(invoked).toContain('get_clipboard_status');
    expect(invoked).toContain('set_clipboard_paused');
    expect(invoked).toContain('copy_clipboard_entry');
    // v1.12.15 + v1.12.16 Standalone Full-Feature High-Speed Photo Viewer & Batch Toolkit
    expect(invoked).toContain('open_photo_folder_in_viewer');
    expect(invoked).toContain('open_photo_viewer_empty');
    expect(invoked).toContain('is_photo_viewer_standalone');
    expect(invoked).toContain('open_main_dashboard_from_viewer');
    expect(invoked).toContain('create_photo_viewer_shortcut');
    expect(invoked).toContain('photo_extract_ico_entry');
    expect(invoked).toContain('photo_extract_pdf_images');
    expect(invoked).toContain('photo_find_duplicates_in_folder');
    expect(invoked).toContain('photo_set_wallpaper');
    expect(invoked).toContain('photo_rename_file');
    expect(invoked).toContain('photo_trash_file');
    expect(invoked).toContain('photo_reveal_in_folder');
    expect(invoked).toContain('photo_extract_animation_frame');
    expect(invoked).toContain('photo_export_animation_frames');
    expect(invoked).toContain('photo_batch_process');
    expect(invoked).toContain('photo_prefetch_sibling');
    expect(photoThumbUrl('pt_abc', true)).toBe('http://pinshot.localhost/photo-thumb/pt_abc');
    expect(photoRawUrl('pt_abc', false)).toBe('pinshot://localhost/photo-raw/pt_abc');
    expect(invoked).toContain('pin_clipboard_entry');
    expect(invoked).toContain('re_annotate_clipboard_entry');
    expect(invoked).toContain('toggle_clipboard_entry_pinned');
    expect(invoked).toContain('update_clipboard_entry_note');
    expect(invoked).toContain('add_manual_clipboard_snippet');
    expect(invoked).toContain('delete_clipboard_entry');
    expect(invoked).toContain('clear_clipboard_entries');
    expect(invoked).toContain('open_clipboard_popup');
    expect(invoked).toContain('close_clipboard_popup');
    // v1.4.2 Native OS Pin Context Menu, Small-Pin Responsive Chrome & 4-Direction Rotation
    expect(invoked).toContain('show_pin_context_menu');
    const pinSrc = readFileSync(resolve(__dirname, '../../views/PinWindowView.svelte'), 'utf8');
    expect(pinSrc).toContain('showPinContextMenu');
    expect(pinSrc).not.toContain('class="ctx-menu');
    // v1.5.0 Paste Stack, Text Cleaners, Teleprompter, Staging Shelf & Video-to-SOP
    expect(invoked).toContain('set_clipboard_queue_mode');
    expect(invoked).toContain('get_clipboard_queue');
    expect(invoked).toContain('enqueue_clipboard_entries');
    expect(invoked).toContain('remove_clipboard_queue_item');
    expect(invoked).toContain('clear_clipboard_queue');
    expect(invoked).toContain('pop_paste_stack_next');
    expect(invoked).toContain('transform_and_copy_clipboard_entry');
    expect(invoked).toContain('merge_copy_clipboard_entries');
    expect(invoked).toContain('open_teleprompter_with_text');
    expect(invoked).toContain('get_teleprompter_text');
    expect(invoked).toContain('set_teleprompter_text');
    expect(invoked).toContain('close_teleprompter_window');
    expect(invoked).toContain('list_staging_shelf');
    expect(invoked).toContain('add_to_staging_shelf');
    expect(invoked).toContain('remove_from_staging_shelf');
    expect(invoked).toContain('clear_staging_shelf');
    expect(invoked).toContain('extract_video_sop_frames');
    // v1.5.1 Cancellable FWPT OAuth Login & Studio UI Polish
    expect(invoked).toContain('cancel_fwpt_account_login');
    // v1.6.0 Dual-Engine Offline OCR (Stage 1 Enhanced Native + Stage 2 PaddleOCR PP-OCRv5)
    expect(invoked).toContain('rerun_ocr_on_active_frame');
    expect(invoked).toContain('get_ocr_engine_status');
    expect(invoked).toContain('download_ppocr_engine');
    expect(invoked).toContain('install_ppocr_engine_from_zip');
    expect(invoked).toContain('uninstall_ppocr_engine');
    expect(invoked).toContain('ensure_whisper_engine_ready');
    // v1.7.0 Smart Table Workbench, In-Place Screen Translation, Bidirectional Privacy Vault & Click-Driven SOP
    expect(invoked).toContain('get_privacy_vault_status');
    expect(invoked).toContain('set_privacy_vault_custom_terms');
    expect(invoked).toContain('clear_privacy_vault');
    expect(invoked).toContain('anonymize_text_with_vault');
    expect(invoked).toContain('restore_text_with_vault');
    expect(invoked).toContain('save_translation_config');
    expect(invoked).toContain('test_translation_config');
    expect(invoked).toContain('translate_ocr_blocks');
    expect(invoked).toContain('store_rendered_png_frame');
    expect(invoked).toContain('copy_rendered_png');
    expect(invoked).toContain('start_sop_recording');
    expect(invoked).toContain('get_sop_recording_state');
    expect(invoked).toContain('pause_or_resume_sop_recording');
    expect(invoked).toContain('capture_sop_manual_step');
    expect(invoked).toContain('finish_sop_recording');
    expect(invoked).toContain('cancel_sop_recording');
    // v1.8.0 Single-Monitor Split-Screen Reference Dock & Dual-Image Split/Curtain Compare
    expect(invoked).toContain('get_split_dock_state');
    expect(invoked).toContain('open_or_toggle_split_dock');
    expect(invoked).toContain('close_split_dock');
    expect(invoked).toContain('set_split_dock_collapsed');
    expect(invoked).toContain('update_split_dock_layout');
    expect(invoked).toContain('fit_active_window_beside_dock');
    expect(invoked).toContain('add_item_to_split_dock');
    expect(invoked).toContain('pop_dock_item_to_pin');
    expect(invoked).toContain('remove_split_dock_item');
    expect(invoked).toContain('reorder_split_dock_item');
    expect(invoked).toContain('clear_split_dock_items');
    expect(invoked).toContain('get_split_compare_session');
    expect(invoked).toContain('open_split_compare');
    expect(invoked).toContain('set_split_compare_slot');
    expect(invoked).toContain('swap_split_compare_slots');
    // v1.8.1 Split-Dock copy/save & Rendered PNG save helpers
    expect(invoked).toContain('copy_split_dock_item');
    expect(invoked).toContain('save_split_dock_item');
    expect(invoked).toContain('save_rendered_png');
    // v1.8.2 SOP Undo & Live Window/Screen Mode Toggle
    expect(invoked).toContain('undo_last_sop_step');
    expect(invoked).toContain('set_sop_capture_active_window');
    // v1.8.4 Zero-FFmpeg Video Trim/Speed, GIF Pause-Before-Save & Transformed Pin OCR/QR
    expect(invoked).toContain('set_gif_recording_paused');
    expect(invoked).toContain('ocr_pin_image');
    expect(invoked).toContain('scan_qr_on_pin');
    // v1.8.6 Custom Storage Locations (Exe-Sibling Default) & Cloud Drive / NAS Direct Sync
    expect(invoked).toContain('get_storage_overview');
    expect(invoked).toContain('update_storage_locations');
    expect(invoked).toContain('open_storage_directory');
    expect(invoked).toContain('sync_storage_to_cloud_nas');
    expect(invoked).toContain('pull_clipboard_from_cloud_nas');
    // v1.8.9 Authenticated Feedback & Self-Service Account Cancellation
    expect(invoked).toContain('submit_fwpt_feedback');
    expect(invoked).toContain('list_fwpt_feedbacks');
    expect(invoked).toContain('mark_fwpt_feedback_read');
    expect(invoked).toContain('delete_fwpt_account_direct');
    // v1.9.0 Studio Recording, Exclusive Window Capture, Camera Bubble, Live Markers & Multi-Track Video Studio
    expect(invoked).toContain('list_recordable_windows');
    expect(invoked).toContain('restart_screen_recording');
    expect(invoked).toContain('add_recording_marker');
    expect(invoked).toContain('get_camera_bubble_config');
    expect(invoked).toContain('open_camera_bubble');
    expect(invoked).toContain('close_camera_bubble');
    expect(invoked).toContain('update_camera_bubble');
    expect(invoked).toContain('load_video_studio_project');
    expect(invoked).toContain('save_video_studio_project');
    expect(invoked).toContain('generate_studio_auto_zooms');
    expect(invoked).toContain('export_studio_video');
    expect(invoked).toContain('import_srt_captions');
    expect(invoked).toContain('export_srt_captions');
    // v1.8.10 Native Win32 Hollow Recording Border, Background Recording Mode & Perf Hardening
    expect(invoked).toContain('hide_recorder_bar');
    expect(invoked).toContain('show_recorder_bar');
    // v1.10.0 Universal Photo Editor Studio (HEIC/AVIF/RAW/PSD/SVG/EXIF/Multi-Format Export)
    expect(invoked).toContain('open_photo_in_editor');
    expect(invoked).toContain('open_frame_in_photo_editor');
    expect(invoked).toContain('open_history_item_in_photo_editor');
    expect(invoked).toContain('get_active_photo_editor_session');
    expect(invoked).toContain('close_photo_editor');
    expect(invoked).toContain('save_edited_photo_binary');
    expect(invoked).toContain('copy_edited_photo_binary');
    expect(invoked).toContain('pin_edited_photo_binary');
    expect(invoked).toContain('upload_edited_photo_binary');
    // v1.10.2 History favorites, rename, reveal in folder, export to folder & atomic batch delete
    expect(invoked).toContain('toggle_history_item_starred');
    expect(invoked).toContain('rename_history_item');
    expect(invoked).toContain('reveal_history_item_in_folder');
    expect(invoked).toContain('export_history_items_to_folder');
    expect(invoked).toContain('delete_history_items_batch');
    // v1.12.0 Universal Media Player, Offline Whisper AI Bilingual Subtitles & Cloud/NAS Poster Wall
    expect(invoked).toContain('open_media_file_in_player');
    expect(invoked).toContain('open_poster_item_in_player');
    expect(invoked).toContain('get_active_media_player_session');
    expect(invoked).toContain('open_media_player_popout');
    expect(invoked).toContain('load_subtitle_file');
    expect(invoked).toContain('extract_embedded_media_subtitle');
    expect(invoked).toContain('register_external_font_file');
    expect(invoked).toContain('get_media_custom_background');
    expect(invoked).toContain('set_media_custom_background');
    expect(invoked).toContain('clear_media_custom_background');
    expect(invoked).toContain('get_whisper_engine_status');
    expect(invoked).toContain('download_whisper_model');
    expect(invoked).toContain('start_whisper_realtime_transcribe');
    expect(invoked).toContain('translate_subtitle_cues');
    expect(invoked).toContain('lookup_study_word');
    expect(invoked).toContain('save_vocab_card');
    expect(invoked).toContain('export_vocab_cards');
    expect(invoked).toContain('export_bilingual_subtitle_file');
    expect(invoked).toContain('get_media_source_presets');
    expect(invoked).toContain('save_media_source');
    expect(invoked).toContain('test_media_source_connection');
    expect(invoked).toContain('scrape_media_source_library');
    expect(invoked).toContain('check_media_pro_feature');
    // v1.12.18 Quick Access Floating Preview Card, Hide Desktop Icons & Beautifier 2.0
    expect(invoked).toContain('get_desktop_icons_hidden');
    expect(invoked).toContain('set_desktop_icons_hidden');
    expect(invoked).toContain('get_quick_access_items');
    expect(invoked).toContain('dismiss_quick_access_item');
    expect(invoked).toContain('close_quick_access_overlay');
    expect(invoked).toContain('quick_access_copy_item');
    expect(invoked).toContain('quick_access_save_item');
    expect(invoked).toContain('quick_access_pin_item');
    expect(invoked).toContain('quick_access_annotate_item');
    expect(invoked).toContain('quick_access_ocr_item');
    expect(invoked).toContain('quick_access_upload_item');
    expect(invoked).toContain('quick_access_reveal_item');
    expect(invoked).toContain('quick_access_delete_item');
    // v1.13.0 Pro Capture, Quick-Access Drag-Out, Live Assist HUD, Annotator 3.0,
    // Branded Share Pages, Pro Photo Assoc/Formats/AI Packs & Desktop Doc Studio
    expect(invoked).toContain('start_quick_access_file_drag');
    expect(invoked).toContain('quick_access_open_video_editor');
    expect(invoked).toContain('open_standalone_annotator');
    expect(invoked).toContain('set_live_assist_draw_mode');
    expect(invoked).toContain('clear_live_assist_drawings');
    expect(invoked).toContain('get_live_assist_state');
    expect(invoked).toContain('upload_share_page_binary');
    expect(invoked).toContain('get_photo_file_association_status');
    expect(invoked).toContain('register_photo_file_associations');
    expect(invoked).toContain('unregister_photo_file_associations');
    expect(invoked).toContain('open_os_default_apps_settings');
    expect(invoked).toContain('photo_inspect_pro_metadata');
    expect(invoked).toContain('photo_extract_tiff_page');
    expect(invoked).toContain('photo_lossless_rotate_jpeg');
    expect(invoked).toContain('photo_strip_exif_privacy');
    expect(invoked).toContain('photo_strip_exif_privacy_batch');
    expect(invoked).toContain('photo_update_exif_datetime');
    expect(invoked).toContain('get_vision_ai_packs');
    expect(invoked).toContain('download_vision_ai_pack');
    expect(invoked).toContain('import_vision_ai_pack_file');
    expect(invoked).toContain('uninstall_vision_ai_pack');
    expect(invoked).toContain('photo_ai_super_res');
    expect(invoked).toContain('photo_ai_smart_cutout');
    expect(invoked).toContain('photo_ai_smart_inpaint');
    expect(invoked).toContain('doc_auto_detect_quad');
    expect(invoked).toContain('doc_scan_enhance_file');
    expect(invoked).toContain('doc_compose_id_card_a4');
    expect(invoked).toContain('doc_export_pptx');
    expect(invoked).toContain('doc_export_docx');
    expect(invoked).toContain('doc_export_encrypted_pdf');
    expect(invoked).toContain('doc_save_frame_to_file');
    expect(invoked).toContain('doc_copy_frame_to_clipboard');
    // v1.14.0 Full Desktop Doc Studio (OCR Table -> XLSX, Editable PPTX/DOCX, Full PDF Toolkit & Cloud OpenAPI)
    expect(invoked).toContain('doc_ocr_table_extract');
    expect(invoked).toContain('doc_export_xlsx');
    expect(invoked).toContain('doc_export_pptx_rich');
    expect(invoked).toContain('doc_export_docx_rich');
    expect(invoked).toContain('doc_pdf_inspect');
    expect(invoked).toContain('doc_pdf_split');
    expect(invoked).toContain('doc_pdf_merge');
    expect(invoked).toContain('doc_pdf_compress_watermark');
    expect(invoked).toContain('doc_pdf_encrypt');
    expect(invoked).toContain('doc_pdf_unlock');
    expect(invoked).toContain('doc_pdf_convert');
    expect(invoked).toContain('doc_cloud_list_dir');
    expect(invoked).toContain('doc_cloud_download_file');
    expect(invoked).toContain('doc_cloud_upload_file');
    // v1.15.0 Full 15-Item Commercial Gap Closure (Formulas, Book Mode, Office->PDF, Visual PDF Editor,
    // Cloud OAuth/Vault Sync, 4 Vertical Tools, Native Vector PDF, CAD Scene, 16-bit RAW, Print, 10k Gallery,
    // Old-Photo AI, Official Hosted Cloud Share Hub, Bezier Auto-Zoom, Silence Cut, Live Window Mask & Subviewport)
    expect(invoked).toContain('doc_recognize_formulas');
    expect(invoked).toContain('doc_book_scan_process');
    expect(invoked).toContain('doc_office_to_pdf');
    expect(invoked).toContain('doc_pdf_render_pages_preview');
    expect(invoked).toContain('doc_load_image_preview_frame');
    expect(invoked).toContain('doc_pdf_apply_visual_edits');
    expect(invoked).toContain('doc_cloud_oauth_authorize');
    expect(invoked).toContain('doc_cloud_sync_vault');
    expect(invoked).toContain('doc_batch_invoices_to_xlsx');
    expect(invoked).toContain('doc_compare_contracts');
    expect(invoked).toContain('doc_auto_count_objects');
    expect(invoked).toContain('doc_save_counted_proof_image');
    expect(invoked).toContain('doc_business_card_to_vcf');
    expect(invoked).toContain('photo_render_pdf_page');
    expect(invoked).toContain('photo_parse_cad_scene');
    expect(invoked).toContain('photo_develop_raw_preview');
    expect(invoked).toContain('photo_compose_print_sheet');
    expect(invoked).toContain('photo_scan_gallery_folder');
    expect(invoked).toContain('photo_set_item_rating_tag');
    expect(invoked).toContain('photo_ai_restore_old_photo');
    expect(invoked).toContain('upload_official_cloud_share_binary');
    expect(invoked).toContain('get_official_cloud_share_stats');
    expect(invoked).toContain('delete_official_cloud_share');
    expect(invoked).toContain('generate_cursor_auto_zooms');
    expect(invoked).toContain('auto_cut_video_silences');
    expect(invoked).toContain('detect_scroll_subviewport');
    expect(invoked).toContain('set_live_assist_masked_windows');
    // v1.16.0 Full 18-Item Ultimate Commercial Parity & Official OneID Personal Cloud Vault
    expect(invoked).toContain('photo_inspect_archive');
    expect(invoked).toContain('photo_decode_archive_entry');
    expect(invoked).toContain('photo_compose_animated_gif');
    expect(invoked).toContain('photo_slice_social_grid');
    expect(invoked).toContain('photo_compose_magazine_collage');
    expect(invoked).toContain('photo_render_psd_layers');
    expect(invoked).toContain('photo_export_psd_layer_png');
    expect(invoked).toContain('save_annotation_project_sidecar');
    expect(invoked).toContain('load_annotation_project_sidecar');
    expect(invoked).toContain('start_timed_capture');
    expect(invoked).toContain('capture_previous_region');
    expect(invoked).toContain('start_auto_scroll_driver');
    expect(invoked).toContain('set_scroll_capture_direction');
    expect(invoked).toContain('capture_isolated_window');
    expect(invoked).toContain('drag_out_existing_file');
    expect(invoked).toContain('save_camera_pip_sidecar');
    expect(invoked).toContain('update_camera_pip_track');
    expect(invoked).toContain('doc_vault_get_quota');
    expect(invoked).toContain('doc_vault_list');
    expect(invoked).toContain('doc_vault_mkdir');
    expect(invoked).toContain('doc_vault_upload_file');
    expect(invoked).toContain('doc_vault_download_file');
    expect(invoked).toContain('doc_vault_trash_action');
    expect(invoked).toContain('doc_vault_sync_local_folder');
    expect(invoked).toContain('doc_extract_exam_questions');
    expect(invoked).toContain('doc_compose_mistake_exam_pdf');
    expect(invoked).toContain('doc_merge_anti_glare_shots');
    expect(invoked).toContain('doc_translate_pdf_document');
    expect(invoked).toContain('doc_pdf_stamp_straddle_seal');
    expect(invoked).toContain('doc_pdf_inspect_forms');
    expect(invoked).toContain('doc_pdf_fill_forms');
    expect(invoked).toContain('doc_evaluate_page_turn_shutter');
    expect(DEFAULT_BEAUTIFY_PRESETS.length).toBeGreaterThanOrEqual(12);
    expect(CAPTURE_SIZE_PRESETS.length).toBeGreaterThanOrEqual(5);
  });

  it('provides exe-sibling default storage settings and built-in Cloud Drive / NAS presets', () => {
    const defaults = createDefaultAppSettings();
    expect(defaults.storageLocations).toEqual({
      imagesDir: '',
      videosDir: '',
      clipboardDir: '',
    });
    expect(defaults.imageUpload.syncImages).toBe(true);
    expect(defaults.imageUpload.syncVideos).toBe(false);
    expect(defaults.imageUpload.syncClipboard).toBe(false);

    const presetIds = CLOUD_NAS_PRESETS.map((p) => p.id);
    expect(CLOUD_NAS_PRESETS.length).toBeGreaterThanOrEqual(12);
    for (const required of [
      'synology_nas',
      'fnos_nas',
      'qnap_nas',
      'ugreen_zspace_nas',
      'nextcloud_webdav',
      'minio_s3',
      'nutstore_webdav',
      'alist_openlist',
      'aliyun_oss',
      'tencent_cos',
      'huawei_obs',
      'qiniu_kodo',
      'cloudflare_r2',
    ]) {
      expect(presetIds).toContain(required);
    }
    for (const preset of CLOUD_NAS_PRESETS) {
      expect(preset.name.trim().length).toBeGreaterThan(0);
      expect(preset.hint.trim().length).toBeGreaterThan(0);
      expect(['webdav', 's3_compatible']).toContain(preset.provider);
    }
  });

  it('packs framed binary IPC payloads with exact 4-byte LE header, UTF-8 CJK meta, and raw payload slice', () => {
    const payload = new Uint8Array([0, 127, 128, 255, 42]);
    const meta = { action: 'copy', pixelFormat: 'rgba', width: 2, height: 1, targetPath: 'C:/截图/测试.png' };
    const packed = packBinaryCommandPayload(meta, payload);

    const view = new DataView(packed.buffer, packed.byteOffset, packed.byteLength);
    const metaLen = view.getUint32(0, true);
    const decodedMeta = JSON.parse(
      new TextDecoder().decode(packed.subarray(4, 4 + metaLen))
    ) as typeof meta;
    expect(decodedMeta).toEqual(meta);
    expect(Array.from(packed.subarray(4 + metaLen))).toEqual([0, 127, 128, 255, 42]);
    expect(packed.byteLength).toBe(4 + metaLen + payload.byteLength);

    // Empty payload still preserves valid framed header
    const emptyPacked = packBinaryCommandPayload({ ok: true }, new Uint8Array(0));
    const emptyLen = new DataView(emptyPacked.buffer).getUint32(0, true);
    expect(emptyPacked.byteLength).toBe(4 + emptyLen);
  });

  it('enforces GPU-accelerated CaptureOverlayView, Ctrl+C copy, multi-monitor fullscreen confirm, and window-level contextmenu exit', () => {
    const overlaySrc = readFileSync(resolve(__dirname, '../../views/CaptureOverlayView.svelte'), 'utf8');
    expect(overlaySrc).not.toContain("overlayCanvas.getContext('2d', { willReadFrequently: true })");
    expect(overlaySrc).toContain('completeCaptureRegionAction');
    expect(overlaySrc).toContain('completeCaptureActionBinary');
    expect(overlaySrc).toContain('switchCaptureDisplay');
    expect(overlaySrc).toContain('oncontextmenu={handleContextMenu}');
    expect(overlaySrc).toContain('record_fullscreen');
    expect(overlaySrc).toContain('listDisplays');
    expect(overlaySrc).toContain('确定截取全屏');
    expect(overlaySrc).toContain('确定开始全屏录屏');
  });

  it('keeps RecordingBorderView click-through and strictly exterior (<=3px border-box) with mp4/gif/scroll modes', () => {
    const borderView = readFileSync(resolve(__dirname, '../../views/RecordingBorderView.svelte'), 'utf8');
    expect(borderView).toContain('pointer-events: none');
    expect(borderView).toContain('box-sizing: border-box');
    expect(borderView).toContain('recording-border-updated');
    expect(borderView).toContain("mode === 'scroll'");
    expect(borderView).toContain('.border-shell.scroll');
  });

  it('prevents macOS WKWebView blob download hacks and unfiltered window-drag handlers', () => {
    const srcRoot = resolve(__dirname, '../..');
    const files = walkFiles(srcRoot, ['.ts', '.svelte']);
    for (const file of files) {
      const content = readFileSync(file, 'utf8');
      expect(content, `Blob <a download> hack found in ${file}`).not.toMatch(/\.download\s*=|<a[^>]+download\b/i);
      expect(content, `Unfiltered startWindowDragging handler found in ${file}`).not.toMatch(
        /onmousedown=\{\s*\(\)\s*=>\s*startWindowDragging\(\)\s*\}/
      );
    }

    const pkg = JSON.parse(readFileSync(resolve(__dirname, '../../../package.json'), 'utf8')) as { version: string };
    expect(APP_VERSION).toBe(pkg.version);
    expect(APP_VERSION).toBe('1.18.0');
    expect(DEFAULT_FREE_PIN_LIMIT).toBe(5);
    expect(TRIAL_DURATION_DAYS).toBe(7);
    expect(AUTO_UPGRADE_LIFETIME_YEARS).toBe(3);

    const videoPreviewSrc = readFileSync(resolve(__dirname, '../../views/VideoPreviewView.svelte'), 'utf8');
    expect(videoPreviewSrc).toContain('transport-bar');
    expect(videoPreviewSrc).toContain('setFullscreen');
    expect(videoPreviewSrc).toContain('is-fullscreen');
    expect(videoPreviewSrc).toContain("'long_image'");
    expect(videoPreviewSrc).not.toContain('max-height: 52vh');
    expect(videoPreviewSrc).not.toMatch(/<video[\s\S]*?\bcontrols\b/);
    expect(videoPreviewSrc).not.toContain('disabled={Boolean(busyLabel) || !ffmpegReady}\n              aria-label="使用可选 FFmpeg 插件精准裁剪');

    const toolbarSrc = readFileSync(resolve(__dirname, '../../components/FloatingToolbar.svelte'), 'utf8');
    expect(toolbarSrc).toContain('bind:clientHeight={measuredH}');

    const typesSrc = readFileSync(resolve(__dirname, '../types.ts'), 'utf8');
    expect(typesSrc).toContain('recordCountdownSeconds: 0');
  });

  it('contains zero third-party brand names, zero hype redaction labels, and zero legacy ¥15 pricing across ui/src', () => {
    const srcRoot = resolve(__dirname, '../..');
    const files = walkFiles(srcRoot, ['.ts', '.svelte', '.css']);
    const bannedTerms = [
      'Snip' + 'aste',
      'Clean' + 'Shot',
      'Pix' + 'Pin',
      'Shot' + 'tr',
      'Share' + 'X',
      'Fast' + 'Stone',
      'Xn' + 'ip',
      'QQ' + '截图',
      '微信' + '截图',
      'AI\\s*' + '脱敏',
      'AI\\s*智能' + '脱敏',
      '¥' + '15',
      '¥' + '48',
      '¥' + '18',
      '¥' + '28',
      '¥' + '68',
      '包头市青山区' + '精诚科创网络科技工作室',
      'Baotou\\s+' + 'Qingshan',
      '92150204' + 'MA7N301753',
    ];
    const forbidden = new RegExp(bannedTerms.join('|'), 'i');

    for (const file of files) {
      const content = readFileSync(file, 'utf8');
      expect(content, `Forbidden copy found in ${file}`).not.toMatch(forbidden);
    }
  });

  it('formats colors, file sizes, durations, filename templates, and frame URIs accurately', () => {
    const sample = formatRgbSample(8, 80, 224);
    expect(sample.hex).toBe('#0850E0');
    expect(sample.rgb).toBe('rgb(8, 80, 224)');
    expect(sample.hsl).toMatch(/^hsl\(\d+, \d+%, \d+%\)$/);

    expect(formatFileSize(0)).toBe('0 B');
    expect(formatFileSize(1536)).toBe('1.5 KB');
    expect(formatFileSize(2 * 1024 * 1024)).toBe('2.00 MB');

    expect(formatDurationMmSs(0)).toBe('00:00');
    expect(formatDurationMmSs(125)).toBe('02:05');

    expect(formatTrialRemainingText(0)).toBe('不足 1 小时');
    expect(formatTrialRemainingText(5 * 3600 * 1000)).toBe('5 小时');
    expect(formatTrialRemainingText((2 * 24 + 11) * 3600 * 1000)).toBe('2 天 11 小时');
    expect(formatTrialRemainingText(3 * 24 * 3600 * 1000)).toBe('3 天');

    const preview = previewFilenameTemplate('PinShot_{type}_{seq}:bad*', 'clip');
    expect(preview).toBe('PinShot_clip_001_bad_');

    expect(frameUrl('f_123', false)).toBe('pinshot://localhost/frame/f_123');
    expect(frameUrl('f_123', true)).toBe('http://pinshot.localhost/frame/f_123');
    expect(frameUrl('', false)).toBe('');

    expect(thumbUrl('f_123', false)).toBe('pinshot://localhost/thumb/f_123');
    expect(thumbUrl('f_123', true)).toBe('http://pinshot.localhost/thumb/f_123');
    expect(thumbUrl('', false)).toBe('');
  });

  it('routes mediaUrl cleanly across Windows WebView2 and macOS/Linux WKWebView with URI encoding', () => {
    expect(mediaUrl('m_42', false)).toBe('pinshot://localhost/media/m_42');
    expect(mediaUrl('m_42', true)).toBe('http://pinshot.localhost/media/m_42');
    expect(mediaUrl('clip 1/a', false)).toBe('pinshot://localhost/media/clip%201%2Fa');
    expect(mediaUrl('', true)).toBe('');
  });

  it('exposes v1.4.0 unified commercial plans (¥30 lifetime & ¥11/yr auto-lifetime), live API URL, and lease date formatting', () => {
    expect(DEFAULT_LICENSE_SERVER_URL).toBe('https://fwpt.cn/pinshot-api');
    expect(createDefaultAppSettings().licenseServerUrl).toBe('https://fwpt.cn/pinshot-api');
    expect(DEFAULT_LIFETIME_PRICE_LABEL).toBe('¥30');
    expect(DEFAULT_YEARLY_PRICE_LABEL).toBe('¥11 / 年');

    expect(COMMERCIAL_PLANS).toHaveLength(2);
    expect(COMMERCIAL_PLANS.map((p) => [p.id, p.priceLabel, p.maxDevices])).toEqual([
      ['pro_lifetime', '¥30', 3],
      ['pro_yearly', '¥11 / 年', 3],
    ]);
    expect(buildPlanCheckoutUrl('pro_lifetime')).toBe(
      'https://fwpt.cn/pinshot.html?plan=pro_lifetime#pricing'
    );
    expect(buildPlanCheckoutUrl('pro_yearly')).toBe(
      'https://fwpt.cn/pinshot.html?plan=pro_yearly#pricing'
    );

    const defEnt = createDefaultEntitlementStatus();
    expect(defEnt.durationYears).toBe(0);
    expect(defEnt.cumulativeYears).toBe(0);
    expect(defEnt.autoUpgradedToLifetime).toBe(false);
    expect(defEnt.autoUpgradeThresholdYears).toBe(3);

    expect(formatEpochDate(0)).toBe('—');
    expect(formatEpochDate(-10)).toBe('—');
    expect(formatEpochDate(Date.UTC(2026, 4, 15))).toMatch(/^2026-05-1[45]$/);
  });

  it('defines all 20 default hotkeys including window capture, silent OCR, split dock, delayed capture, paste stack, teleprompter, recording marker, and clipboard history', () => {
    const defaults = createDefaultAppSettings().hotkeys;
    expect(DEFAULT_HOTKEYS).toHaveLength(20);
    expect(defaults).toHaveLength(20);

    const captureWin = defaults.find((h) => h.action === 'capture_window');
    const ocrSilent = defaults.find((h) => h.action === 'capture_text_silent');
    expect(captureWin?.shortcut).toBe('Alt+F1');
    expect(ocrSilent?.shortcut).toBe('Alt+Shift+O');

    const recordFull = defaults.find((h) => h.action === 'record_screen');
    const recordRegion = defaults.find((h) => h.action === 'record_region');
    const delayCap = defaults.find((h) => h.action === 'delay_capture');
    const togglePins = defaults.find((h) => h.action === 'toggle_all_pins');
    const toggleDock = defaults.find((h) => h.action === 'toggle_split_dock');
    const cbHist = defaults.find((h) => h.action === 'clipboard_history');
    const pasteStack = defaults.find((h) => h.action === 'paste_stack_next');
    const teleprompter = defaults.find((h) => h.action === 'toggle_teleprompter');
    const recMarker = defaults.find((h) => h.action === 'recording_marker');
    expect(recordFull?.shortcut).toBe('CommandOrControl+Shift+R');
    expect(recordFull?.label).toBe('全屏录屏（开始/停止）');
    expect(recordRegion?.shortcut).toBe('Alt+Shift+R');
    expect(recordRegion?.label).toBe('区域录屏');
    expect(delayCap?.shortcut).toBe('CommandOrControl+F1');
    expect(togglePins?.shortcut).toBe('Shift+F3');
    expect(toggleDock?.shortcut).toBe('CommandOrControl+Shift+D');
    expect(cbHist?.shortcut).toBe('CommandOrControl+Shift+V');
    expect(pasteStack?.shortcut).toBe('CommandOrControl+Alt+V');
    expect(teleprompter?.shortcut).toBe('CommandOrControl+Shift+P');
    expect(recMarker?.shortcut).toBe('CommandOrControl+Shift+M');
  });

  it('keeps consumer purchase & paywall surfaces free of cryptographic/protocol jargon', () => {
    const jargonRe = /Ed25519|PKCE|OneID|验签|租约/i;
    const paywallSrc = readFileSync(resolve(__dirname, '../../views/PaywallView.svelte'), 'utf8');
    const proTabSrc = readFileSync(resolve(__dirname, '../../components/ProMembershipTab.svelte'), 'utf8');
    const loginModalSrc = readFileSync(
      resolve(__dirname, '../../components/AccountLoginModal.svelte'),
      'utf8'
    );
    expect(paywallSrc, 'Jargon leaked in PaywallView.svelte').not.toMatch(jargonRe);
    expect(proTabSrc, 'Jargon leaked in ProMembershipTab.svelte').not.toMatch(jargonRe);
    expect(loginModalSrc, 'Jargon leaked in AccountLoginModal.svelte').not.toMatch(jargonRe);

    for (const plan of COMMERCIAL_PLANS) {
      expect(plan.desc).not.toMatch(/Linux|Ed25519|租约|OneID/i);
      if (plan.tier === 'pro_lifetime') {
        expect(plan.v2UpgradePolicy).toContain('5 折');
      }
    }

    const portalPath = resolve(__dirname, '../../../../../index/pinshot.html');
    if (existsSync(portalPath)) {
      const portalSrc = readFileSync(portalPath, 'utf8');
      expect(portalSrc, 'Jargon leaked in index/pinshot.html').not.toMatch(jargonRe);
      expect(portalSrc, 'Linux leaked in index/pinshot.html').not.toMatch(/\bLinux\b/i);
    }
  });

  it('enforces Windows DWM anti-ghosting, main-thread deadlock guards, and direct in-app login contracts', () => {
    const apiSrc = readFileSync(resolve(__dirname, '../api.ts'), 'utf8');
    expect(apiSrc).toContain("'login_fwpt_account_direct'");
    expect(apiSrc).toContain("'register_fwpt_account_direct'");

    const libRs = readFileSync(resolve(__dirname, '../../../../src-tauri/src/lib.rs'), 'utf8');
    expect(libRs).toContain('commands::license::login_fwpt_account_direct');
    expect(libRs).toContain('commands::license::register_fwpt_account_direct');
    expect(libRs).toContain('windows::configure_main_window_dwm');
    expect(libRs).not.toContain('prewarm_handle.run_on_main_thread');

    const clipboardRs = readFileSync(
      resolve(__dirname, '../../../../src-tauri/src/commands/clipboard.rs'),
      'utf8'
    );
    expect(clipboardRs).toMatch(/pub async fn open_clipboard_popup\b/);
    expect(clipboardRs).toMatch(/pub async fn open_teleprompter_with_text\b/);

    const captureRs = readFileSync(
      resolve(__dirname, '../../../../src-tauri/src/commands/capture.rs'),
      'utf8'
    );
    expect(captureRs).toMatch(/pub async fn focus_overlay_window\b/);
    expect(captureRs).toContain('CaptureInFlightGuard');
    expect(captureRs).toContain('hide_windows_for_screen_capture');
    expect(captureRs).toContain('wait_for_compositor_after_hide');

    const settingsRs = readFileSync(
      resolve(__dirname, '../../../../src-tauri/src/commands/settings.rs'),
      'utf8'
    );
    expect(settingsRs).toMatch(/pub async fn show_main_window\b/);

    const winPlatformRs = readFileSync(
      resolve(__dirname, '../../../../crates/pinshot-platform/src/windows.rs'),
      'utf8'
    );
    expect(winPlatformRs).toContain('disable_window_dwm_transitions');
    expect(winPlatformRs).toContain('flush_dwm_composition');
    expect(winPlatformRs).toContain('show_native_recording_border');
    expect(winPlatformRs).toContain('SetWindowRgn');
    expect(winPlatformRs).toContain('Win32FastScreenCapturer');
    expect(winPlatformRs).toContain('SW_SHOWNOACTIVATE');
    expect(winPlatformRs).not.toContain('AttachThreadInput(');

    const recorderBarSrc = readFileSync(
      resolve(__dirname, '../../views/RecorderBarView.svelte'),
      'utf8'
    );
    expect(recorderBarSrc).toContain('hideRecorderBar');
    expect(recorderBarSrc).toContain('recorder-bar-hidden');
  });

  it('enforces Refined Studio Precision UI consistency across main tabs, modals, and theme-aware tool windows', () => {
    const tokensCss = readFileSync(resolve(__dirname, '../styles/tokens.css'), 'utf8');
    expect(tokensCss).toContain('.studio-header');
    expect(tokensCss).toContain('.studio-modal-card');
    expect(tokensCss).toContain('.studio-kbd');
    expect(tokensCss).toContain('--hud-surface:');
    expect(tokensCss).toContain('prefers-reduced-motion: reduce');

    const dashboardSrc = readFileSync(resolve(__dirname, '../../views/DashboardView.svelte'), 'utf8');
    expect(dashboardSrc).toContain('PRIMARY_CARDS');
    expect(dashboardSrc).toContain('STUDIO_CARDS');
    expect(dashboardSrc).toContain('QUICK_CARDS');
    expect(dashboardSrc).toContain('formatDisplayLabel');

    // Theme-aware independent tool windows must rely on tokens.css rather than hardcoded dark-only root backgrounds
    for (const rel of ['SplitDockView.svelte', 'SplitCompareView.svelte', 'ClipboardPopupView.svelte']) {
      const src = readFileSync(resolve(__dirname, `../../views/${rel}`), 'utf8');
      expect(src, `${rel} must use var(--bg-canvas)`).toContain('var(--bg-canvas)');
      expect(src, `${rel} must not hardcode dark #0b1120 or #0f172a backgrounds`).not.toMatch(
        /background\s*:\s*#(0b1120|0f172a|131c31)\b/i
      );
    }

    // Floating HUD bars must set explicit foreground text color against dark HUD surface
    for (const rel of ['RecorderBarView.svelte', 'GifBarView.svelte', 'SopBarView.svelte']) {
      const src = readFileSync(resolve(__dirname, `../../views/${rel}`), 'utf8');
      expect(src, `${rel} must use var(--hud-surface)`).toContain('var(--hud-surface)');
      expect(src, `${rel} must set color: var(--text-on-hud)`).toContain('color: var(--text-on-hud)');
    }
  });
});
