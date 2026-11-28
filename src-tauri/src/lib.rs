// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

/**
 * Main entry point for the Tauri application.
 * project: Lap
 * author:  julyx10
 * date:    2024-08-08
 */
use tauri::{Emitter, Manager};

#[cfg(all(feature = "vm-rig", feature = "gpu-providers"))]
compile_error!("vm-rig excludes GPU providers; use --no-default-features --features vm-rig");

pub mod t_advanced_ai;
pub mod t_ai;
pub mod t_ai_png;
pub mod t_apple_sidecar;
pub mod t_cluster;
pub mod t_cmds;
pub mod t_collage;
pub mod t_common;
pub mod t_models;
pub mod t_media_tools;
pub mod t_maps;
mod t_email;
pub mod t_search;
pub mod t_config;
pub mod t_dedup;
pub mod t_embedded_jpeg;
pub mod t_enhance;
pub mod t_face;
pub mod t_face_suggest;
pub mod t_folder_rules;
pub mod t_heif;
pub mod t_http;
pub mod t_image;
pub mod t_edit_recipe;
pub mod t_edit_mask;
pub mod t_edit_local;
pub mod t_edit_balance;
pub mod t_edit_select;
pub mod t_gpu;
pub mod t_curves;
mod t_edit_tools;
pub mod t_jpeg;
pub mod t_jxl;
pub mod t_lens;
pub mod t_libraw;
pub mod t_menu;
pub mod t_migration;
pub mod t_tag_groups;
pub mod t_motion_photo;
pub mod t_pasteboard;
pub mod t_picasa;
pub mod t_protocol;
pub mod t_similar;
pub mod t_sqlite;
mod t_startup;
pub mod t_storage;
pub mod t_thumb_cache;
pub mod slabs;
pub mod t_face_thumb;
pub mod t_utils;
pub mod t_video;
pub mod t_xmp;
pub mod scheduler;
pub mod native_grid;
pub mod lap_render;
pub use self as lap_core;

pub use crate as lap_cache;
pub use t_cmds::merge_person;
pub use t_storage as lap_storage;
pub use t_storage::projections;

/// Destroy every window except main (image viewer, settings, ...) as main closes.
#[cfg(not(target_os = "macos"))]
fn close_other_windows(app_handle: &tauri::AppHandle) {
    for (_, window) in app_handle.webview_windows() {
        if window.label() != "main" {
            if let Err(err) = window.destroy() {
                eprintln!("Failed to close window: {}", err);
            }
        }
    }
}

/// Wait (at most `timeout`) for this process's WebView2 processes to exit.
/// With their windows destroyed they shut down by themselves, but only finish if the
/// app is still running; exiting first orphans them for several seconds.
#[cfg(target_os = "windows")]
fn wait_for_webview_processes(timeout: std::time::Duration) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, WaitForMultipleObjects, PROCESS_SYNCHRONIZE,
    };
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut webview = Vec::new(); // (pid, parent pid) of every msedgewebview2.exe
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("msedgewebview2.exe") {
                webview.push((entry.th32ProcessID, entry.th32ParentProcessID));
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        // The browser process is our child; its renderer, GPU and helper processes are its children.
        let mut ours = vec![GetCurrentProcessId()];
        let mut i = 0;
        while i < ours.len() {
            let parent = ours[i];
            ours.extend(webview.iter().filter(|(_, p)| *p == parent).map(|(pid, _)| *pid));
            i += 1;
        }
        let handles: Vec<HANDLE> = ours[1..].iter()
            .filter_map(|pid| OpenProcess(PROCESS_SYNCHRONIZE, false, *pid).ok())
            .take(64) // MAXIMUM_WAIT_OBJECTS
            .collect();
        if !handles.is_empty() {
            WaitForMultipleObjects(&handles, true, timeout.as_millis() as u32);
        }
        for handle in handles {
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(any(windows, test))]
fn missing_runtime_dll(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    (error.contains("dll") || error.contains("loadlibrary"))
        && ["error 126", "os error 126", "0x8007007e", "module could not be found", "dll was not found"]
            .iter().any(|marker| error.contains(marker))
}

#[cfg(windows)]
fn has_vc_runtime() -> bool {
    use std::os::windows::process::CommandExt;
    let arch = if cfg!(target_arch = "aarch64") { "ARM64" } else { "X64" };
    let key = format!(r"HKLM\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\{arch}");
    std::process::Command::new("reg.exe").args(["query", &key, "/v", "Installed"])
        .creation_flags(0x08000000).output().is_ok_and(|out| out.status.success()
            && String::from_utf8_lossy(&out.stdout).lines().any(|line| {
                let mut fields = line.split_whitespace();
                fields.next() == Some("Installed") && fields.next() == Some("REG_DWORD") && fields.next() == Some("0x1")
            }))
}

#[test]
fn missing_dll_diagnostic_excludes_model_and_gpu_failures() {
    assert!(missing_runtime_dll("LoadLibrary failed with error 126"));
    assert!(!missing_runtime_dll("invalid ONNX model"));
    assert!(!missing_runtime_dll("CUDA out of memory"));
    assert!(!missing_runtime_dll("LoadLibrary failed with error 193"));
}


/// The main function is the entry point for the Tauri application.
#[tokio::main]
pub async fn run() {
    // Keep one addressable identifier for the crash log, Tauri paths and isolated QA profiles.
    let identifier = std::hint::black_box(env!("LAPCASA_APP_IDENTIFIER"));
    t_config::set_app_identifier(identifier);
    t_startup::record("process_started");
    std::panic::set_hook(Box::new(|panic_info| {
        use std::io::Write;
        let entry = format!("{} {panic_info}\n{}\n", chrono::Utc::now(), std::backtrace::Backtrace::force_capture());
        if let Ok(dir) = t_config::get_app_data_dir() {
            if std::fs::create_dir_all(&dir).is_ok() {
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("crash.log")) {
                    let _ = file.write_all(entry.as_bytes());
                }
            }
        }
        let _ = std::io::stderr().write_all(entry.as_bytes());
    }));

    let builder = tauri::Builder::default();
    let builder = t_protocol::register_protocols(builder);

    let run_result = builder
        // Restore main only after its frontend is mounted. Even maximizing a
        // saved window can expose it before an explicit visibility restore.
        .plugin(tauri_plugin_window_state::Builder::default()
            .skip_initial_state("main")
            .with_denylist(&["startup"])
            .build()) // macOS: ~/Library/Application Support/{APP_NAME}/window-state.json
        .plugin(tauri_plugin_dialog::init())
        .manage(t_video::VideoManager::default())
        .manage(t_ai::AiState(std::sync::Mutex::new(t_ai::AiEngine::new())))
        .manage(t_face::FaceState(std::sync::Arc::new(
            std::sync::Mutex::new(t_face::FaceEngine::new()),
        )))
        .manage(t_cmds::IndexCancellation(std::sync::Arc::new(
            std::sync::Mutex::new(std::collections::HashMap::new()),
        )))
        .manage(t_cmds::ImportCancellation(std::sync::Arc::new(std::sync::Mutex::new(
            t_cmds::ImportState::default(),
        ))))
        .manage(t_face::FaceIndexCancellation(std::sync::Arc::new(
            std::sync::atomic::AtomicBool::new(false),
        )))
        .manage(t_face::FaceIndexingStatus(std::sync::Arc::new(
            std::sync::Mutex::new(false),
        )))
        .manage(t_face::FaceIndexProgressState(std::sync::Arc::new(
            std::sync::Mutex::new(t_face::FaceIndexProgress {
                current: 0,
                total: 0,
                faces_found: 0,
                phase: "indexing".to_string(),
            }),
        )))
        .manage(t_dedup::DedupState::default())
        .manage(t_similar::SimilarState::default())
        .setup(|_app| {
            t_video::init_ffmpeg_path(&_app.handle());
            t_storage::catalogue::prepare_startup();
            t_startup::record("webviews_created");
            t_media_tools::init(&_app.handle());
            // Selection sessions load when the editor prepares a photo, not while Library opens.
            #[cfg(not(feature = "vm-rig"))]
            {
                let handle = _app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_millis(350));
                    if !t_cmds::EXTERNAL_SEARCH_READY.load(std::sync::atomic::Ordering::Acquire) { continue; }
                    match t_cmds::consume_external_search() {
                        Ok(Some(payload)) => {
                            let _ = handle.emit("external-search", &payload);
                            // Activation is authorized only by an explicit CLI --show.
                            if payload.get("focus").and_then(serde_json::Value::as_bool) == Some(true) {
                                if let Some(window) = handle.get_webview_window("main") {
                                    let _ = window.unminimize();
                                    let _ = window.show();
                                    let _ = window.set_focus();
                                }
                            }
                        }
                        Ok(None) => {}
                        Err(error) => eprintln!("External search handoff: {error}"),
                    }
                });
            }
            let background_enabled = !cfg!(feature = "vm-rig") && t_config::load_app_config()
                .map(|config| config.process_library_in_background)
                .unwrap_or(false);
            t_advanced_ai::set_background_enabled(background_enabled);
            if background_enabled {
                t_advanced_ai::start_ai_worker(_app.handle().clone());
            }
            t_menu::install_app_menu(&_app.handle())?;

            #[cfg(windows)]
            if let Some(window) = _app.get_webview_window("main") {
                if let Err(error) = t_utils::set_windows_taskbar_icon(&window) {
                    eprintln!("Failed to set taskbar icon: {error}");
                }
            }

            #[cfg(not(target_os = "macos"))]
            if let Some(window) = _app.get_webview_window("main") {
                if let Err(e) = window.set_decorations(false) {
                    eprintln!("Failed to disable main window decorations: {}", e);
                }
            }

            // tauri.windows.conf.json sets zoomHotkeysEnabled=true so wry sets
            // both IsZoomControlEnabled and IsPinchZoomEnabled to true at WebView
            // creation. That combination is what allows Chromium to synthesize
            // wheel+ctrlKey events for touchpad pinch. Touchscreen pinch is still
            // handled by our pointer-event logic (with `touch-action: none`).

            // Create the database on startup. The full page scan runs later so
            // it does not hold the window blank while the library opens.
            t_startup::record("database_opening");
            let initialized = t_sqlite::create_db_deferred_check();
            if let Err(ref e) = initialized {
                eprintln!("Failed to initialize database: {}", e);
            }
            t_startup::record("database_ready");
            {
                let app_handle = _app.handle().clone();
                std::thread::spawn(move || {
                    // A slow opening must not compete with a full database scan.
                    while !t_startup::is_finished() {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    std::thread::sleep(std::time::Duration::from_secs(15));
                    match t_sqlite::verify_db_integrity() {
                        Some(true) => { let _ = app_handle.emit("database-corrupted", ()); }
                        Some(false) if initialized.is_ok() => {
                            if let Err(e) = t_storage::catalogue::cleanup_after_startup() { eprintln!("Recovery cleanup skipped: {e}"); }
                        }
                        _ => {}
                    }
                });
            }

            // Initialize video HTTP server for Linux
            #[cfg(target_os = "linux")]
            t_http::init_video_http_server();

            // Cleanup video cache
            t_video::init_video_cache(&_app.handle());

            if !t_sqlite::is_database_corrupted() {
                if let Err(e) = t_utils::restore_album_scopes(&_app.handle()) {
                    eprintln!("Failed to restore asset scopes: {}", e);
                }
            }

            // Initialize AI Engine only when background processing is enabled.
            if background_enabled && t_ai::AiEngine::resource_model_dir(_app.handle())
                .is_ok_and(|dir| t_models::available("search", &dir)) {
                let app_handle_bg = _app.handle().clone();
                std::thread::spawn(move || {
                if !t_advanced_ai::background_enabled() {
                    return;
                }
                let ai_state = app_handle_bg.state::<t_ai::AiState>();
                let mut ai_engine = ai_state.0.lock().unwrap_or_else(|e| e.into_inner());
                match ai_engine.load_models(&app_handle_bg) {
                    Ok(_) => println!("AI Engine started successfully"),
                    Err(e) => {
                        eprintln!("Failed to start AI Engine: {}", e);
                        ai_engine.unload_models();
                        #[cfg(windows)]
                        if missing_runtime_dll(&e) && !has_vc_runtime() {
                            crate::t_ai::set_runtime_notice(Some("Image search is unavailable. Install the Microsoft Visual C++ Redistributable for this computer and restart LapCasa.".into()));
                        }
                    }
                }
                if !t_advanced_ai::background_enabled() {
                    ai_engine.unload_models();
                }
            });
            }

            if !t_sqlite::is_database_corrupted() {
                t_utils::start_folder_mtime_sync(_app.handle().clone());
            }

            // Open devtools in development mode
            // #[cfg(debug_assertions)] // only include this block in debug builds
            // {
            //     let window = app.get_webview_window("main").unwrap();
            //     window.open_devtools();
            // }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "startup" {
                if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                    // Closing startup cancels launch; normal handoff uses destroy().
                    for (_, other) in window.app_handle().webview_windows() {
                        let _ = other.destroy();
                    }
                }
                return;
            }
            if window.label() != "main" {
                return;
            }

            match event {
                tauri::WindowEvent::Focused(true)
                | tauri::WindowEvent::Moved(_)
                | tauri::WindowEvent::Resized(_) => {
                    crate::scheduler::record_interaction(crate::scheduler::InteractionSource::Window);
                }
                _ => {}
            }

            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // macOS convention: closing the window hides it; the app stays
                // alive and can be reopened via the Dock icon (handled by
                // RunEvent::Reopen). Real quit keeps using the native Quit menu.
                #[cfg(target_os = "macos")]
                {
                    api.prevent_close();
                    let _ = window.hide();
                }

                // Elsewhere the main window closes normally and takes every other
                // window (image viewer, settings, ...) with it; the app exits when the
                // last one is gone. Destroying the windows releases their WebView2
                // controllers, so the WebView processes shut down with the app instead
                // of being orphaned (app_handle.exit() alone never drops them).
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = api;
                    close_other_windows(window.app_handle());
                }
            }
        })
        .on_menu_event(|app, event| {
            t_menu::handle_menu_event(app, event);
        })
        .invoke_handler(tauri::generate_handler![
            t_startup::startup_library_loading,
            t_startup::startup_finished,
            t_maps::local_map_info,
            t_maps::local_map_tile,
            t_models::model_packs,
            t_models::model_download,
            t_models::model_cancel,
            t_models::media_tool_status,
            t_media_tools::media_tool_notice,
            t_media_tools::media_tool_dismiss,
            native_grid::native_grid_place,
            native_grid::native_grid_show,
            native_grid::native_grid_refresh,
            native_grid::native_grid_scroll_to,
            native_grid::native_grid_select,
            native_grid::native_grid_scroll_ratio,
            native_grid::native_grid_marks,
            t_picasa::picasa_import_defaults,
            t_picasa::picasa_import_preview,
            t_picasa::picasa_import_apply,
            t_picasa::picasa_import_open_report,
            // library
            t_cmds::get_app_config,
            t_cmds::set_background_processing,
            t_cmds::get_ai_progress,
            t_cmds::get_file_ai_info,
            t_cmds::set_experimental_ai_config,
            t_cmds::get_supported_format_extensions,
            t_cmds::get_ffmpeg_backed_image_extensions,
            t_cmds::check_gstreamer_available,
            t_cmds::set_last_selected_item_index,
            t_cmds::get_db_storage_dir,
            t_cmds::is_using_custom_db_storage,
            t_cmds::change_db_storage_dir,
            t_cmds::reset_db_storage_dir,
            t_cmds::is_database_corrupted,
            t_cmds::get_library_info,
            t_cmds::save_library_state,
            t_cmds::get_library_state,
            t_cmds::get_current_library_state,
            // album
            t_cmds::get_all_albums,
            t_cmds::get_all_album_folders,
            t_cmds::get_album,
            t_cmds::check_album_accessibility,
            t_cmds::recount_album,
            t_cmds::get_album_visible_counts,
            t_cmds::add_album,
            t_cmds::edit_album,
            t_cmds::remove_album,
            t_cmds::reorder_albums,
            t_cmds::set_album_cover,
            t_cmds::index_album,
            t_cmds::cancel_indexing,
            t_cmds::get_index_recovery_info,
            t_cmds::clear_index_recovery_info,
            // folder
            t_cmds::select_folder,
            t_cmds::fetch_folder,
            t_cmds::count_folder,
            t_cmds::list_album_subfolders,
            t_folder_rules::list_folder_tree,
            t_folder_rules::list_drives,
            t_folder_rules::add_album_root,
            t_folder_rules::get_folder_rules,
            t_folder_rules::set_folder_rule,
            t_cmds::create_folder,
            t_cmds::rename_folder,
            t_cmds::move_folder,
            t_cmds::move_folder_outside_library,
            t_cmds::copy_folder,
            t_cmds::delete_folder,
            t_cmds::delete_folder_permanently,
            t_cmds::reveal_path,
            t_cmds::take_external_search,
            t_cmds::open_external_url,
            t_cmds::set_desktop_wallpaper,
            t_cmds::get_external_app_display_name,
            t_cmds::open_file_with_app,
            t_cmds::open_files_with_app,
            t_cmds::choose_external_app,
            t_cmds::forget_external_app,
            t_cmds::email_files_draft,
            t_cmds::adjust_files_taken_date,
            t_cmds::set_files_location,
            t_cmds::create_picture_collage,
            t_cmds::create_poster_tiles,
            t_cmds::export_pictures_to_folder,
            t_cmds::has_picasa_original,
            t_cmds::revert_to_picasa_original,
            t_cmds::get_date_histogram,
            // file query
            t_cmds::get_query_count_and_sum,
            t_cmds::get_query_time_line,
            t_cmds::get_query_files,
            t_cmds::search_plain_photos,
            t_cmds::search_categories,
            t_cmds::cancel_plain_search,
            t_cmds::get_grouped_query_rows,
            t_cmds::get_folder_sections,
            t_cmds::get_group_file_ids,
            t_cmds::get_grouped_file_position,
            t_cmds::get_query_file_ids,
            t_cmds::get_library_visible_counts,
            t_cmds::get_query_file_position,
            // smart album
            t_cmds::get_smart_query_count_and_sum,
            t_cmds::get_smart_query_time_line,
            t_cmds::get_smart_query_files,
            t_cmds::get_smart_grouped_query_rows,
            t_cmds::get_smart_group_file_ids,
            t_cmds::get_smart_query_file_ids,
            t_cmds::get_smart_query_file_position,
            // collection
            t_cmds::list_collections,
            t_cmds::get_collection_counts,
            t_cmds::create_collection,
            t_cmds::rename_collection,
            t_cmds::delete_collection,
            t_cmds::reorder_collections,
            t_cmds::add_files_to_collection,
            t_cmds::remove_files_from_collection,
            t_cmds::get_collection_selection_counts,
            t_cmds::clear_collection,
            t_cmds::get_collection_file_ids,
            t_cmds::get_file_collections,
            t_cmds::get_collection_count_and_sum,
            t_cmds::get_collection_files,
            t_cmds::get_collection_grouped_query_rows,
            t_cmds::get_collection_group_file_ids,
            t_cmds::get_collection_query_file_ids,
            // folder file query
            t_cmds::get_files_by_ids,
            t_cmds::get_selection_summary,
            t_cmds::get_folder_files,
            t_cmds::sync_album_folder_mtimes,
            t_cmds::refresh_album_subfolders,
            t_cmds::is_directory_accessible,
            t_cmds::is_directory_empty,
            t_cmds::get_folder_thumb_count,
            // file operations
            t_cmds::edit_image,
            t_cmds::calculate_inscribed_crop,
            t_cmds::save_image_recipe,
            t_cmds::restore_image_recipe,
            t_cmds::get_rendered_faces,
            t_cmds::copy_edited_image,
            t_cmds::copy_images,
            t_cmds::rename_file,
            t_cmds::move_file,
            t_cmds::move_file_outside_library,
            t_cmds::copy_file,
            t_cmds::import_file,
            t_cmds::import_and_organize,
            t_cmds::cancel_import_and_organize,
            t_cmds::import_url,
            t_cmds::import_from_drag,
            t_cmds::get_drag_payload,
            t_cmds::import_file_bytes,
            t_cmds::has_importable_clipboard,
            t_cmds::import_clipboard,
            t_cmds::delete_file,
            t_cmds::delete_file_permanently,
            t_cmds::delete_db_file,
            t_cmds::batch_delete_files,
            // file metadata
            t_cmds::edit_file_comment,
            t_cmds::clean_unused_thumbnail_cache,
            t_cmds::get_file_thumb,
            t_cmds::get_file_thumb_by_id,
            t_cmds::get_file_thumbs,
            t_cmds::get_file_info,
            t_cmds::update_file_info,
            t_cmds::refresh_selected_file_info,
            t_cmds::prepare_motion_photo_video,
            t_cmds::add_file_to_db,
            t_cmds::check_file_exists,
            t_cmds::set_file_rotate,
            t_cmds::get_file_has_tags,
            // favorite
            t_cmds::get_favorite_folders,
            t_cmds::get_folder_favorite,
            t_cmds::set_folder_favorite,
            t_cmds::get_folder_search_excluded,
            t_cmds::set_folder_search_excluded,
            t_cmds::get_folder_faces_excluded,
            t_cmds::set_folder_faces_excluded,
            t_cmds::get_folder_ai_excluded,
            t_cmds::set_folder_ai_excluded,
            t_cmds::set_file_favorite,
            t_cmds::set_file_hidden,
            t_cmds::set_show_hidden_pictures,
            t_cmds::set_file_rating,
            t_cmds::set_file_culling_flag,
            t_cmds::toggle_auto_enhance,
            t_cmds::set_lucky_style,
            t_cmds::copy_all_effects,
            t_cmds::paste_all_effects,
            t_cmds::batch_edit_images,
            t_cmds::render_edit_draft,
            t_cmds::save_effect_mask,
            t_cmds::select_status,
            t_cmds::select_prepare,
            t_gpu::gpu_status,
            t_gpu::gpu_dismiss_prompt,
            t_gpu::gpu_install,
            t_cmds::select_points,
            t_cmds::select_region,
            t_cmds::automask_balance,
            t_cmds::automask_auto,
            t_cmds::batch_update_file_metadata,
            // tag
            t_cmds::get_tag_group_name,
            t_cmds::get_tag_groups,
            t_cmds::save_tag_group,
            t_cmds::reorder_tag_groups,
            t_cmds::delete_tag_group,
            t_cmds::move_tags_to_group,
            t_cmds::get_all_tags,
            t_cmds::get_tag_counts,
            t_cmds::get_tag_name,
            t_cmds::create_tag,
            t_cmds::rename_tag,
            t_cmds::delete_tag,
            t_cmds::get_tags_for_file,
            t_cmds::add_tag_to_file,
            t_cmds::remove_tag_from_file,
            t_cmds::get_tag_selection_counts,
            t_cmds::apply_tags_to_files,
            // calendar
            t_cmds::get_taken_dates,
            // camera
            t_cmds::get_camera_info,
            t_cmds::get_lens_info,
            // location
            t_cmds::get_location_info,
            t_cmds::get_gps_map_points,
            // settings
            t_cmds::get_package_info,
            t_cmds::get_build_time,
            t_cmds::get_storage_file_info,
            // ai
            t_cmds::check_ai_status,
            t_cmds::get_image_search_model_status,
            t_cmds::set_image_search_model,
            t_cmds::generate_embedding,
            t_cmds::search_similar_images,
            // person (face recognition)
            t_cmds::index_faces,
            t_cmds::cancel_face_index,
            t_cmds::reset_faces,
            t_cmds::is_face_indexing,
            t_cmds::get_face_stats,
            t_cmds::get_persons,
            t_cmds::get_persons_page,
            t_cmds::rename_person,
            t_cmds::delete_person,
            t_cmds::merge_person,
            t_cmds::get_faces_for_file,
            t_cmds::get_person_face_boxes,
            t_cmds::compute_face_suggestions,
            t_cmds::confirm_face_suggestions,
            t_cmds::reject_face_suggestions,
            t_cmds::undo_reject_face_suggestions,
            t_cmds::exclude_faces_from_person,
            t_cmds::refresh_person_suggestions,
            t_cmds::confirm_ignored_faces,
            t_cmds::get_person_ignored_faces,
            t_cmds::restore_globally_ignored_faces,
            t_cmds::get_person_thumbnail,
            // dedup
            t_cmds::dedup_start_scan,
            t_cmds::dedup_get_scan_status,
            t_cmds::dedup_cancel_scan,
            t_cmds::dedup_list_groups,
            t_cmds::dedup_get_overview,
            t_cmds::dedup_set_keep,
            t_cmds::dedup_delete,
            t_cmds::similar_start_scan,
            t_cmds::similar_get_scan_status,
            t_cmds::similar_cancel_scan,
            t_cmds::similar_get_eligible_count,
            t_cmds::similar_list_groups,
            t_cmds::similar_get_overview,
            t_cmds::similar_get_group,
            t_cmds::similar_set_keep,
            t_cmds::similar_has_scan,
            // video
            t_video::prepare_video,
            t_video::cancel_video_prepare,
            t_video::clear_video_cache,
            // backup / restore
            t_cmds::get_db_storage_info,
            t_cmds::backup_catalogue,
            t_cmds::parse_backup_file,
            t_cmds::restore_catalogue,
            // scheduler / cooperative yielding
            t_cmds::report_ui_interaction,
            t_cmds::set_ui_interaction_active,
        ])
        .build({
            let mut context = tauri::tauri_build_context!();
            context.config_mut().identifier = identifier.to_owned();
            context
        });

    match run_result {
        Ok(app) => {
            app.run(move |_app_handle, event| match event {
                // An explicit exit (app.exit(), the process plugin) ends the event loop
                // with every window still open, orphaning the WebView2 processes. Close
                // the windows instead; the last one to go requests the exit again, with
                // no code, and the app exits then.
                #[cfg(not(target_os = "macos"))]
                tauri::RunEvent::ExitRequested { code: Some(_), api, .. }
                    if !_app_handle.webview_windows().is_empty() =>
                {
                    api.prevent_exit();
                    // Destroying skips CloseRequested, where the window-state plugin
                    // records each window; record them while they still exist.
                    use tauri_plugin_window_state::AppHandleExt;
                    let _ = _app_handle.save_window_state(tauri_plugin_window_state::StateFlags::all());
                    for (_, window) in _app_handle.webview_windows() {
                        let _ = window.destroy();
                    }
                }
                tauri::RunEvent::ExitRequested { .. } => {
                    if let Err(error) = t_thumb_cache::shutdown() { eprintln!("{error}"); }
                }
                #[cfg(target_os = "windows")]
                tauri::RunEvent::Exit => wait_for_webview_processes(std::time::Duration::from_secs(5)),
                // macOS: clicking the Dock icon of a running app reopens it.
                // When the main window is hidden (closed-to-hide), show it again.
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Reopen { .. } => {
                    if let Some(window) = _app_handle.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
                _ => {}
            });
        }
        Err(err) => {
            eprintln!("Error while running application: {}", err);
        }
    }
}
