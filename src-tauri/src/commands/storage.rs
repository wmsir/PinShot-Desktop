use crate::state::AppState;
use pinshot_core::{
    clamp_clipboard_max_items, is_pinshot_managed_cache_filename, upsert_clipboard_entry,
    CaptureHistoryItem, CaptureHistoryKind, ClipboardEntry, StorageLocationsConfig,
    StorageOverviewStatus,
};
use pinshot_platform::{detect_common_storage_targets, probe_directory_writable};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;

const STORAGE_MAX_HISTORY_ITEMS: usize = 1000;

fn dir_size_and_file_count(dir: &Path, max_depth: usize) -> (u64, u32) {
    let mut total_bytes = 0u64;
    let mut total_files = 0u32;
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Ok(meta) = entry.metadata() {
                total_bytes = total_bytes.saturating_add(meta.len());
                total_files = total_files.saturating_add(1);
            }
        } else if path.is_dir() && max_depth > 0 {
            let (b, c) = dir_size_and_file_count(&path, max_depth - 1);
            total_bytes = total_bytes.saturating_add(b);
            total_files = total_files.saturating_add(c);
        }
    }
    (total_bytes, total_files)
}

/// Returns `true` when `a` and `b` refer to the exact same underlying filesystem path
/// (handling Windows/macOS case-insensitive volumes, trailing separators, and symlinks/junctions).
fn paths_refer_to_same_location(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if let (Ok(ca), Ok(cb)) = (fs::canonicalize(a), fs::canonicalize(b)) {
        if ca == cb {
            return true;
        }
    }
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let norm = |p: &Path| {
            p.to_string_lossy()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_ascii_lowercase()
        };
        if norm(a) == norm(b) {
            return true;
        }
    }
    false
}

/// Moves one managed file without ever leaving a truncated copy behind: a rename when both
/// directories are on the same volume, otherwise copy to a temp name, check the size, then
/// rename into place and delete the source. Returns `true` when the file now lives only at `dst`.
fn move_file_safely(src: &Path, dst: &Path) -> bool {
    if paths_refer_to_same_location(src, dst) {
        // Never delete `src` when `src` and `dst` resolve to the same physical file
        // (e.g. case-only directory rename on Windows NTFS / macOS APFS or symlink alias).
        return true;
    }
    let Ok(src_len) = fs::metadata(src).map(|m| m.len()) else {
        return false;
    };
    if let Ok(dst_meta) = fs::metadata(dst) {
        // Same name already in the target (e.g. an earlier, interrupted move). Only treat it as
        // done when it is a complete copy of a *distinct* file; otherwise keep the source intact.
        if dst_meta.is_file() && dst_meta.len() == src_len {
            let _ = fs::remove_file(src);
            return true;
        }
        return false;
    }
    if fs::rename(src, dst).is_ok() {
        return true;
    }
    let Some(fname) = dst.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let tmp = dst.with_file_name(format!(".{fname}.pinshot-move.tmp"));
    let copied = fs::copy(src, &tmp).is_ok_and(|n| n == src_len);
    if !copied || fs::rename(&tmp, dst).is_err() {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    let _ = fs::remove_file(src);
    true
}

/// Moves PinShot-managed files from `src_dir` to `dst_dir`. Returns `(moved, failed)`.
fn migrate_managed_subdir_files(src_dir: &Path, dst_dir: &Path) -> (u32, u32) {
    if paths_refer_to_same_location(src_dir, dst_dir) || !src_dir.is_dir() {
        return (0, 0);
    }
    let Ok(entries) = fs::read_dir(src_dir) else {
        return (0, 0);
    };
    let mut moved = 0u32;
    let mut failed = 0u32;
    let mut dir_ready = false;
    for entry in entries.flatten() {
        let src = entry.path();
        if !src.is_file() {
            continue;
        }
        let Some(fname) = src.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !is_pinshot_managed_cache_filename(fname) {
            continue;
        }
        if !dir_ready {
            if fs::create_dir_all(dst_dir).is_err() {
                failed = failed.saturating_add(1);
                continue;
            }
            dir_ready = true;
        }
        if move_file_safely(&src, &dst_dir.join(fname)) {
            moved = moved.saturating_add(1);
        } else {
            failed = failed.saturating_add(1);
        }
    }
    (moved, failed)
}

/// Points a record at the copy in `new_dir`, but only when the file really left its old place;
/// a file that could not be moved keeps its original (still valid) path.
fn rewrite_path_into_dir(old_path: &str, new_dir: &Path) -> Option<String> {
    if Path::new(old_path).is_file() {
        return None;
    }
    let fname = crate::state::extract_cross_platform_file_name(old_path)?;
    let candidate = new_dir.join(fname);
    if candidate.is_file() {
        Some(candidate.to_string_lossy().into_owned())
    } else {
        None
    }
}

/// Resolves an adopted/imported record's path strictly to a leaf filename inside `target_dir`
/// without rejecting records whose original path also exists on this machine (e.g. local adopt
/// or same-drive portable/NAS folder).
fn adopt_path_into_dir(raw_path: &str, target_dir: &Path) -> Option<String> {
    let fname = crate::state::extract_cross_platform_file_name(raw_path)?;
    let candidate = target_dir.join(fname);
    if candidate.is_file() {
        Some(candidate.to_string_lossy().into_owned())
    } else {
        None
    }
}

fn build_storage_overview(st: &AppState) -> StorageOverviewStatus {
    let (images_custom, videos_custom, clipboard_custom) = st
        .settings
        .lock()
        .map(|s| {
            (
                !s.storage_locations.images_dir.trim().is_empty(),
                !s.storage_locations.videos_dir.trim().is_empty(),
                !s.storage_locations.clipboard_dir.trim().is_empty(),
            )
        })
        .unwrap_or((false, false, false));

    let images_dir = st.effective_images_dir();
    let videos_dir = st.effective_videos_dir();
    let clipboard_dir = st.effective_clipboard_dir();

    let (images_bytes, images_count) = dir_size_and_file_count(&images_dir, 2);
    let (videos_bytes, videos_count) = dir_size_and_file_count(&videos_dir, 2);
    let (clipboard_bytes, clipboard_count) = dir_size_and_file_count(&clipboard_dir, 2);

    let detected_targets =
        detect_common_storage_targets(&st.default_storage_root, st.is_exe_sibling_writable);

    StorageOverviewStatus {
        exe_sibling_root: st.default_storage_root.to_string_lossy().into_owned(),
        is_exe_sibling_writable: st.is_exe_sibling_writable,
        app_data_dir: st.app_data_dir.to_string_lossy().into_owned(),
        effective_images_dir: images_dir.to_string_lossy().into_owned(),
        effective_videos_dir: videos_dir.to_string_lossy().into_owned(),
        effective_clipboard_dir: clipboard_dir.to_string_lossy().into_owned(),
        images_using_custom: images_custom,
        videos_using_custom: videos_custom,
        clipboard_using_custom: clipboard_custom,
        images_bytes,
        images_count,
        videos_bytes,
        videos_count,
        clipboard_bytes,
        clipboard_count,
        detected_targets,
    }
}

#[tauri::command]
pub async fn get_storage_overview(app: AppHandle) -> Result<StorageOverviewStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        build_storage_overview(&st)
    })
    .await
    .map_err(|e| format!("读取存储配置线程异常: {e}"))
}

#[tauri::command]
pub async fn update_storage_locations(
    app: AppHandle,
    locations: StorageLocationsConfig,
    migrate_existing: Option<bool>,
) -> Result<StorageOverviewStatus, String> {
    let do_migrate = migrate_existing.unwrap_or(true);
    let app_clone = app.clone();
    let overview =
        tauri::async_runtime::spawn_blocking(move || -> Result<StorageOverviewStatus, String> {
            let st = app_clone.state::<AppState>();
            let cleaned = StorageLocationsConfig {
                images_dir: locations.images_dir.trim().to_string(),
                videos_dir: locations.videos_dir.trim().to_string(),
                clipboard_dir: locations.clipboard_dir.trim().to_string(),
            };

            let new_images = if cleaned.images_dir.is_empty() {
                st.default_storage_root.join("images")
            } else {
                PathBuf::from(&cleaned.images_dir)
            };
            let new_videos = if cleaned.videos_dir.is_empty() {
                st.default_storage_root.join("videos")
            } else {
                PathBuf::from(&cleaned.videos_dir)
            };
            let new_clipboard = if cleaned.clipboard_dir.is_empty() {
                st.default_storage_root.join("clipboard")
            } else {
                PathBuf::from(&cleaned.clipboard_dir)
            };

            probe_directory_writable(&new_images)
                .map_err(|e| format!("图片存储目录不可写: {e}"))?;
            probe_directory_writable(&new_videos)
                .map_err(|e| format!("视频存储目录不可写: {e}"))?;
            probe_directory_writable(&new_clipboard)
                .map_err(|e| format!("剪贴板存储目录不可写: {e}"))?;

            st.flush_pending_persistence();

            let old_images = st.effective_images_dir();
            let old_videos = st.effective_videos_dir();
            let old_clipboard = st.effective_clipboard_dir();

            let mut moved_total = 0u32;
            let mut failed_total = 0u32;
            let mut tally = |(m, f): (u32, u32)| {
                moved_total = moved_total.saturating_add(m);
                failed_total = failed_total.saturating_add(f);
            };
            if do_migrate {
                if !paths_refer_to_same_location(&new_images, &old_images) {
                    let new_captures = new_images.join("captures");
                    let new_gifs = new_images.join("gifs");
                    let new_thumbs = new_images.join("thumbs");
                    tally(migrate_managed_subdir_files(
                        &old_images.join("captures"),
                        &new_captures,
                    ));
                    tally(migrate_managed_subdir_files(
                        &old_images.join("gifs"),
                        &new_gifs,
                    ));
                    tally(migrate_managed_subdir_files(
                        &old_images.join("thumbs"),
                        &new_thumbs,
                    ));

                    if let Ok(mut history) = st.history.lock() {
                        for item in history.iter_mut() {
                            if item.kind == CaptureHistoryKind::Recording {
                                continue;
                            }
                            let dst_sub = if item.kind == CaptureHistoryKind::Gif {
                                &new_gifs
                            } else {
                                &new_captures
                            };
                            if let Some(updated) = rewrite_path_into_dir(&item.file_path, dst_sub) {
                                item.file_path = updated;
                            }
                            if let Some(thumb) = item.thumbnail_path.as_deref() {
                                if let Some(updated_thumb) =
                                    rewrite_path_into_dir(thumb, &new_thumbs)
                                {
                                    item.thumbnail_path = Some(updated_thumb);
                                }
                            }
                        }
                    }
                }

                if !paths_refer_to_same_location(&new_videos, &old_videos) {
                    let new_recordings = new_videos.join("recordings");
                    let new_covers = new_videos.join("covers");
                    tally(migrate_managed_subdir_files(
                        &old_videos.join("recordings"),
                        &new_recordings,
                    ));
                    tally(migrate_managed_subdir_files(
                        &old_videos.join("covers"),
                        &new_covers,
                    ));

                    if let Ok(mut history) = st.history.lock() {
                        for item in history.iter_mut() {
                            if item.kind != CaptureHistoryKind::Recording {
                                continue;
                            }
                            if let Some(updated) =
                                rewrite_path_into_dir(&item.file_path, &new_recordings)
                            {
                                item.file_path = updated;
                            }
                            if let Some(thumb) = item.thumbnail_path.as_deref() {
                                if let Some(updated_thumb) =
                                    rewrite_path_into_dir(thumb, &new_covers)
                                {
                                    item.thumbnail_path = Some(updated_thumb);
                                }
                            }
                        }
                    }
                }

                if !paths_refer_to_same_location(&new_clipboard, &old_clipboard) {
                    let new_cb_images = new_clipboard.join("images");
                    tally(migrate_managed_subdir_files(
                        &old_clipboard.join("images"),
                        &new_cb_images,
                    ));

                    if let Ok(mut entries) = st.clipboard_entries.lock() {
                        for entry in entries.iter_mut() {
                            if let Some(img_path) = entry.image_path.as_deref() {
                                if let Some(updated) =
                                    rewrite_path_into_dir(img_path, &new_cb_images)
                                {
                                    entry.image_path = Some(updated);
                                }
                            }
                        }
                    }
                }
            } else {
                // Adopt & merge existing index files from a shared cloud/NAS sync folder without overwriting local entries.
                // Confine every imported file path strictly to leaf filenames inside the configured storage subdirs.
                let new_captures = new_images.join("captures");
                let new_gifs = new_images.join("gifs");
                let new_thumbs = new_images.join("thumbs");
                let new_recordings = new_videos.join("recordings");
                let new_covers = new_videos.join("covers");
                let new_cb_images = new_clipboard.join("images");

                let target_hist_file = new_images.join("history.json");
                if !paths_refer_to_same_location(&new_images, &old_images)
                    && target_hist_file.is_file()
                {
                    if let Ok(raw) = fs::read_to_string(&target_hist_file) {
                        if let Ok(remote_items) =
                            serde_json::from_str::<Vec<CaptureHistoryItem>>(&raw)
                        {
                            if let Ok(mut guard) = st.history.lock() {
                                let mut seen: HashSet<String> =
                                    guard.iter().map(|h| h.id.clone()).collect();
                                for mut item in remote_items {
                                    if seen.insert(item.id.clone()) {
                                        let target_dir = match item.kind {
                                            CaptureHistoryKind::Recording => &new_recordings,
                                            CaptureHistoryKind::Gif => &new_gifs,
                                            _ => &new_captures,
                                        };
                                        item.file_path =
                                            adopt_path_into_dir(&item.file_path, target_dir)
                                                .unwrap_or_default();
                                        item.thumbnail_path = item.thumbnail_path.as_deref().and_then(
                                            |tp| {
                                                let td = if item.kind == CaptureHistoryKind::Recording
                                                {
                                                    &new_covers
                                                } else {
                                                    &new_thumbs
                                                };
                                                adopt_path_into_dir(tp, td)
                                            },
                                        );
                                        guard.push(item);
                                    }
                                }
                                guard.sort_by_key(|a| std::cmp::Reverse(a.created_at));
                                guard.truncate(STORAGE_MAX_HISTORY_ITEMS);
                            }
                        }
                    }
                }

                let target_cb_file = new_clipboard.join("clipboard.json");
                if !paths_refer_to_same_location(&new_clipboard, &old_clipboard)
                    && target_cb_file.is_file()
                {
                    if let Ok(raw) = fs::read_to_string(&target_cb_file) {
                        if let Ok(mut remote_entries) =
                            serde_json::from_str::<Vec<ClipboardEntry>>(&raw)
                        {
                            let max_items = st
                                .settings
                                .lock()
                                .map(|s| clamp_clipboard_max_items(s.clipboard_max_items as usize))
                                .unwrap_or(pinshot_core::DEFAULT_CLIPBOARD_MAX_ITEMS);
                            remote_entries.sort_by_key(|e| e.updated_at);
                            if let Ok(mut guard) = st.clipboard_entries.lock() {
                                for mut entry in remote_entries {
                                    entry.image_path = entry
                                        .image_path
                                        .as_deref()
                                        .and_then(|p| adopt_path_into_dir(p, &new_cb_images));
                                    let _ = upsert_clipboard_entry(&mut guard, entry, max_items);
                                }
                            }
                        }
                    }
                }
            }

            let updated_settings = {
                let mut guard = st
                    .settings
                    .lock()
                    .map_err(|_| "settings lock poisoned".to_string())?;
                guard.storage_locations = cleaned;
                let snap = guard.clone();
                st.persist_settings(&snap);
                snap
            };

            st.set_storage_writer_paths(&new_images, &new_clipboard);

            // Rewrite both lists at their new locations right away.
            st.persist_history();
            st.persist_clipboard_entries();
            st.flush_pending_persistence();

            let _ = app_clone.emit("settings-updated", &updated_settings);
            let _ = app_clone.emit("history-updated", true);
            let _ = app_clone.emit("clipboard-updated", true);

            if failed_total > 0 {
                crate::windows::show_action_result_toast(
                    &app_clone,
                    &st,
                    "部分文件未能迁移",
                    &format!(
                        "已移动 {moved_total} 个，{failed_total} 个仍留在原目录（记录仍指向原位置，可稍后重试）"
                    ),
                    "warning",
                );
            }

            Ok(build_storage_overview(&st))
        })
        .await
        .map_err(|e| format!("更新存储位置线程异常: {e}"))??;

    Ok(overview)
}

#[tauri::command]
pub async fn open_storage_directory(app: AppHandle, target: String) -> Result<(), String> {
    let dir = {
        let st = app.state::<AppState>();
        match target.trim().to_ascii_lowercase().as_str() {
            "images" | "image" => st.effective_images_dir(),
            "videos" | "video" => st.effective_videos_dir(),
            "clipboard" => st.effective_clipboard_dir(),
            "root" | "default" => st.default_storage_root.clone(),
            "appdata" => st.app_data_dir.clone(),
            _ => st.effective_images_dir(),
        }
    };
    let _ = fs::create_dir_all(&dir);
    let dir_str = dir.to_string_lossy().into_owned();
    app.opener()
        .open_path(dir_str, None::<&str>)
        .map_err(|e| format!("打开目录失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_location_migration_never_deletes_file_and_adopt_confines_paths() {
        let base = std::env::temp_dir().join(format!(
            "pinshot_storage_guard_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let dir = base.join("Captures");
        fs::create_dir_all(&dir).expect("create dir");
        let file = dir.join("hist_0123456789abcdef.png");
        fs::write(&file, b"png-bytes").expect("write file");

        assert!(paths_refer_to_same_location(&dir, &dir));
        #[cfg(target_os = "windows")]
        {
            let upper_dir = base.join("CAPTURES");
            assert!(paths_refer_to_same_location(&dir, &upper_dir));
            let upper_file = upper_dir.join("hist_0123456789abcdef.png");
            assert!(
                move_file_safely(&file, &upper_file),
                "case-only same path must be a no-op"
            );
            assert!(
                file.is_file(),
                "moving a file onto a different-case alias of itself must never delete it"
            );
            assert_eq!(fs::read(&file).expect("read"), b"png-bytes");
        }

        // Adopt & merge must keep valid files inside target_dir while rejecting traversal
        let adopted = adopt_path_into_dir(&file.to_string_lossy(), &dir);
        assert_eq!(adopted, Some(file.to_string_lossy().into_owned()));

        let remote_adopted = adopt_path_into_dir(
            r"Z:\OtherPC\PinShot\captures\hist_0123456789abcdef.png",
            &dir,
        );
        assert_eq!(remote_adopted, Some(file.to_string_lossy().into_owned()));

        let outside = base.join("outside.png");
        fs::write(&outside, b"secret").expect("write outside");
        assert_eq!(
            adopt_path_into_dir(&outside.to_string_lossy(), &dir),
            None,
            "adopt must not expose files outside target_dir"
        );
        assert_eq!(adopt_path_into_dir("../../etc/passwd", &dir), None);

        let _ = fs::remove_dir_all(&base);
    }
}
