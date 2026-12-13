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

fn migrate_managed_subdir_files(src_dir: &Path, dst_dir: &Path) {
    if src_dir == dst_dir || !src_dir.is_dir() {
        return;
    }
    if fs::create_dir_all(dst_dir).is_err() {
        return;
    }
    let Ok(entries) = fs::read_dir(src_dir) else {
        return;
    };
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
        let dst = dst_dir.join(fname);
        if !dst.exists() && fs::copy(&src, &dst).is_ok() {
            let _ = fs::remove_file(&src);
        }
    }
}

fn rewrite_path_into_dir(old_path: &str, new_dir: &Path) -> Option<String> {
    let fname = crate::state::extract_cross_platform_file_name(old_path)?;
    let candidate = new_dir.join(fname);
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

            if do_migrate {
                if new_images != old_images {
                    let new_captures = new_images.join("captures");
                    let new_gifs = new_images.join("gifs");
                    let new_thumbs = new_images.join("thumbs");
                    migrate_managed_subdir_files(&old_images.join("captures"), &new_captures);
                    migrate_managed_subdir_files(&old_images.join("gifs"), &new_gifs);
                    migrate_managed_subdir_files(&old_images.join("thumbs"), &new_thumbs);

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

                if new_videos != old_videos {
                    let new_recordings = new_videos.join("recordings");
                    let new_covers = new_videos.join("covers");
                    migrate_managed_subdir_files(&old_videos.join("recordings"), &new_recordings);
                    migrate_managed_subdir_files(&old_videos.join("covers"), &new_covers);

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

                if new_clipboard != old_clipboard {
                    let new_cb_images = new_clipboard.join("images");
                    migrate_managed_subdir_files(&old_clipboard.join("images"), &new_cb_images);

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
                let target_hist_file = new_images.join("history.json");
                if new_images != old_images && target_hist_file.is_file() {
                    if let Ok(raw) = fs::read_to_string(&target_hist_file) {
                        if let Ok(remote_items) =
                            serde_json::from_str::<Vec<CaptureHistoryItem>>(&raw)
                        {
                            if let Ok(mut guard) = st.history.lock() {
                                let mut seen: HashSet<String> =
                                    guard.iter().map(|h| h.id.clone()).collect();
                                for item in remote_items {
                                    if seen.insert(item.id.clone()) {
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
                if new_clipboard != old_clipboard && target_cb_file.is_file() {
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
                                for entry in remote_entries {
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

            if let Ok(hist) = st.history.lock() {
                st.persist_history(&hist);
            }
            if let Ok(entries) = st.clipboard_entries.lock() {
                st.persist_clipboard_entries(&entries);
            }
            st.flush_pending_persistence();

            let _ = app_clone.emit("settings-updated", &updated_settings);
            let _ = app_clone.emit("history-updated", true);
            let _ = app_clone.emit("clipboard-updated", true);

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
