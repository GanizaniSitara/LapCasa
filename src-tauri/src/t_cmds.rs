/**
 * Tauri commands for frontend-backend communication.
 * project: Lap
 * author:  julyx10
 * date:    2024-08-08
 */
use crate::t_config::{self, AppConfig, LibraryInfo, LibraryState};
use crate::t_advanced_ai;
use crate::t_face;
use crate::t_image;
use crate::t_apple_sidecar::{
    apple_aae_sidecar_paths, build_apple_sidecar_rename_plan,
    collect_original_rename_db_names, collect_replaced_file_ids_for_targets,
    delete_apple_aae_sidecars, preflight_rename_plan, resolve_group_primary_target,
    rollback_copied_transfers, rollback_rename_changes, rollback_renamed_sidecars,
};
use crate::t_similar;
use crate::t_sqlite::{
    ACamera, ACollection, ACollectionOrder, ACollectionSelectionCount, AFile, AFileCollection, AFolder, ALens, ALocation, ATag, ATagFileState,
    ATagSelectionCount, AThumb, ATimeLine, Album, AlbumDisplayOrder, FolderSection, GroupedQueryResult, ImageSearchParams, Person,
    PersonPage, PersonPageRequest, QueryParams, SmartQueryParams,
};
use crate::t_storage;
use crate::t_utils;
use crate::{t_ai, t_common, t_sqlite};

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

// Serialize a scoped metadata refresh with library switching. A refresh may
// open several connections, all of which must resolve to the same library.
pub(crate) static FILE_REFRESH_LIBRARY_LOCK: Mutex<()> = Mutex::new(());

static EXTERNAL_SEARCH_LOCK: Mutex<()> = Mutex::new(());
pub(crate) static EXTERNAL_SEARCH_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn consume_external_search() -> Result<Option<serde_json::Value>, String> {
    let _guard = EXTERNAL_SEARCH_LOCK.lock().map_err(|e| e.to_string())?;
    let path = t_config::get_app_data_dir()?.join("external-search.json");
    let claimed = path.with_file_name(format!("external-search.taken-{}.json",std::process::id()));
    match fs::rename(&path,&claimed) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    }
    let contents = fs::read_to_string(&claimed);
    // Remove even malformed requests rather than repeatedly trying them forever.
    fs::remove_file(&claimed).map_err(|e| e.to_string())?;
    serde_json::from_str(&contents.map_err(|e| e.to_string())?).map(Some).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn take_external_search() -> Result<Option<serde_json::Value>, String> {
    // Frontend subscribes before invoking: the poller must not consume a request
    // during startup while there is no event listener yet.
    EXTERNAL_SEARCH_READY.store(true, std::sync::atomic::Ordering::Release);
    consume_external_search()
}

// A disable cancels every scan from the previous generation, even after re-enabling.
static INDEX_CANCEL_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

// cancellation token for indexing
pub struct IndexCancellation(pub Arc<Mutex<HashMap<i64, bool>>>);
pub struct ImportCancellation(pub Arc<Mutex<ImportState>>);

pub struct ImportState {
    cancelled: bool,
    running: bool,
}

impl Default for ImportState {
    fn default() -> Self {
        Self { cancelled: false, running: false }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportOrganizeFinished {
    result: Option<crate::t_utils::ImportOrganizeResult>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbRequest {
    pub file_id: i64,
    pub file_path: Option<String>,
    pub file_type: Option<i64>,
    pub orientation: Option<i32>,
    pub album_id: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportedFormatExtensions {
    pub image: Vec<String>,
    pub raw: Vec<String>,
    pub video: Vec<String>,
    pub options: Vec<ExtensionOption>,
}

// build info
include!(concat!(env!("OUT_DIR"), "/build_info.rs"));

// library

/// get app config (libraries list and current library)
#[tauri::command]
pub async fn get_app_config() -> Result<AppConfig, String> {
    t_config::load_app_config()
}

#[tauri::command]
pub async fn get_ai_progress() -> Result<t_advanced_ai::AiProgress, String> {
    let mut trace = crate::t_protocol::ThumbnailTrace::new(0, "query_ai_progress");
    let result = t_advanced_ai::ai_progress();
    trace.mark("done", 0);
    result
}

#[derive(Debug, Serialize)]
pub struct FileAiInfo {
    ai_tags: Option<String>,
    ai_objects: Option<String>,
    ocr_text: Option<String>,
    description: Option<String>,
}

#[tauri::command]
pub async fn get_file_ai_info(file_id: i64) -> Result<FileAiInfo, String> {
    let conn = t_sqlite::open_conn()?;
    let (ai_tags, ai_objects, ocr_text): (Option<String>, Option<String>, Option<String>) = conn
        .query_row("SELECT ai_tags, ai_objects, ocr_text FROM afiles WHERE id = ?1", [file_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        }).map_err(|e| e.to_string())?;
    let description = if t_config::load_app_config()?.ai_description_enabled {
        t_advanced_ai::ai_description(ai_tags.as_deref(), ai_objects.as_deref(), ocr_text.as_deref())
    } else { None };
    Ok(FileAiInfo { ai_tags, ai_objects, ocr_text, description })
}

#[tauri::command]
pub fn set_experimental_ai_config(
    app_handle: AppHandle,
    scene: bool,
    objects: bool,
    ocr: bool,
    description: bool,
) -> Result<AppConfig, String> {
    let config = t_config::update_app_config(|config| {
        config.ai_scene_detection_enabled = scene;
        config.ai_object_detection_enabled = objects;
        config.ai_ocr_enabled = ocr;
        config.ai_description_enabled = description;
        Ok(config.clone())
    })?;
    t_advanced_ai::experimental_config_changed();
    if t_advanced_ai::background_enabled() {
        t_advanced_ai::start_ai_worker(app_handle.clone());
    }
    let _ = app_handle.emit("experimental-ai-config-changed", ());
    Ok(config)
}

#[tauri::command]
pub async fn set_background_processing(app_handle: AppHandle, enabled: bool) -> Result<(), String> {
    // Process overlapping toggles in order while config and cancellation state change.
    static SETTINGS_CHANGE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _change = SETTINGS_CHANGE.lock().await;
    run_command(move || {
        t_config::update_app_config(|config| {
            config.process_library_in_background = enabled;
            Ok(())
        })?;
        t_advanced_ai::set_background_enabled(enabled);
        if enabled {
            t_advanced_ai::start_ai_worker(app_handle.clone());
            if !t_sqlite::is_database_corrupted() {
                t_utils::start_folder_mtime_sync(app_handle.clone());
            }
        } else {
            t_utils::stop_folder_mtime_sync();
            INDEX_CANCEL_GENERATION.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            let faces = app_handle.state::<t_face::FaceIndexCancellation>();
            faces.0.store(true, std::sync::atomic::Ordering::Release);
        }
        // Inference can hold an engine for seconds. Recheck the current setting
        // after acquiring each engine so a newer toggle wins.
        tauri::async_runtime::spawn_blocking(move || reconcile_background_models(app_handle));
        Ok(())
    }).await
}

fn reconcile_background_models(app: AppHandle) {
    if !t_advanced_ai::background_enabled() {
        let faces = app.state::<t_face::FaceState>();
        let mut engine = faces.0.lock().unwrap_or_else(|e| e.into_inner());
        if !t_advanced_ai::background_enabled() { engine.unload_models(); }
    }
    let ai = app.state::<t_ai::AiState>();
    let mut engine = ai.0.lock().unwrap_or_else(|e| e.into_inner());
    if t_advanced_ai::background_enabled() {
        if let Err(error) = engine.load_models(&app) {
            eprintln!("Failed to load AI models: {error}");
        }
    }
    if !t_advanced_ai::background_enabled() { engine.unload_models(); }
}

fn extension_description(ext: &str) -> &'static str {
    match ext {
        "3fr" => "Hasselblad RAW",
        "3gp" => "3GPP Multimedia",
        "arw" => "Sony Alpha RAW",
        "asf" => "Advanced Systems Format",
        "avi" => "Audio Video Interleave",
        "avif" => "AV1 Image File Format",
        "bmp" => "Bitmap Image File",
        "cr2" => "Canon RAW 2",
        "cr3" => "Canon RAW 3",
        "crw" => "Canon RAW",
        "dcr" => "Kodak RAW",
        "dds" => "DirectDraw Surface",
        "dng" => "Digital Negative",
        "dpx" => "Digital Picture Exchange",
        "erf" => "Epson RAW",
        "exr" => "OpenEXR High Dynamic Range Image",
        "flv" => "Flash Video",
        "gif" => "Graphics Interchange Format",
        "hdr" => "Radiance High Dynamic Range Image",
        "heic" => "High Efficiency Image Container",
        "heif" => "High Efficiency Image File",
        "hevc" => "High Efficiency Video Coding",
        "hif" => "HEIF Image File",
        "j2c" => "JPEG 2000 Codestream",
        "j2k" => "JPEG 2000 Codestream",
        "jp2" => "JPEG 2000 Image",
        "jpc" => "JPEG 2000 Codestream",
        "jpeg" => "Joint Photographic Experts Group",
        "jfif" => "JPEG File Interchange Format",
        "jpf" => "JPEG 2000 Image",
        "jpg" => "Joint Photographic Experts Group",
        "jpx" => "JPEG 2000 Extended Image",
        "jxl" => "JPEG XL",
        "kdc" => "Kodak Digital Camera RAW",
        "m2ts" => "Blu-ray BDAV Video",
        "m4v" => "MPEG-4 Video",
        "mdc" => "Minolta RAW",
        "mef" => "Mamiya RAW",
        "mkv" => "Matroska Video",
        "mod" => "Camcorder Video",
        "mos" => "Leaf RAW",
        "mov" => "QuickTime Movie",
        "mp4" => "MPEG-4 Video",
        "mpeg" => "Moving Picture Experts Group Video",
        "mpg" => "MPEG Video",
        "mrw" => "Minolta RAW",
        "mts" => "AVCHD Video",
        "nef" => "Nikon Electronic Format",
        "nrw" => "Nikon RAW",
        "orf" => "Olympus RAW Format",
        "pef" => "Pentax Electronic File",
        "png" => "Portable Network Graphics",
        "psd" => "Photoshop Document",
        "qoi" => "Quite OK Image",
        "raf" => "Fujifilm RAW",
        "raw" => "Generic Camera RAW",
        "rgbe" => "Radiance RGBE Image",
        "rw2" => "Panasonic RAW 2",
        "rwl" => "Leica RAW",
        "sr2" => "Sony RAW 2",
        "srf" => "Sony RAW Format",
        "srw" => "Samsung RAW",
        "tga" => "Truevision Targa Image",
        "tif" => "Tagged Image File",
        "tiff" => "Tagged Image File Format",
        "tod" => "JVC HD Camcorder Video",
        "ts" => "MPEG Transport Stream",
        "webm" => "WebM Video",
        "webp" => "Web Picture Format",
        "wmv" => "Windows Media Video",
        _ => "File Format",
    }
}

fn extension_option(ext: &str) -> ExtensionOption {
    ExtensionOption {
        value: ext.to_string(),
        label: format!(
            "{} ({})",
            ext.to_ascii_uppercase(),
            extension_description(ext)
        ),
    }
}

/// get supported file format extensions for smart album filters
#[tauri::command]
pub fn get_supported_format_extensions() -> SupportedFormatExtensions {
    let image: Vec<String> = t_common::NORMAL_IMGS
        .iter()
        .chain(t_common::FFMPEG_BACKED_IMGS.iter())
        .map(|ext| ext.to_string())
        .collect();
    let raw: Vec<String> = t_common::RAW_IMGS
        .iter()
        .map(|ext| ext.to_string())
        .collect();
    let video: Vec<String> = t_common::VIDEOS.iter().map(|ext| ext.to_string()).collect();
    let mut options: Vec<ExtensionOption> = image
        .iter()
        .chain(raw.iter())
        .chain(video.iter())
        .map(|ext| extension_option(ext))
        .collect();
    options.sort_by(|a, b| a.value.cmp(&b.value));

    SupportedFormatExtensions {
        image,
        raw,
        video,
        options,
    }
}

/// Return formats whose preview pixels are generated through the bundled
/// FFmpeg sidecar, so the frontend can avoid racing the preview with a
/// thumbnail placeholder.
#[tauri::command]
pub fn get_ffmpeg_backed_image_extensions() -> Vec<String> {
    t_common::FFMPEG_BACKED_IMGS
        .iter()
        .map(|ext| (*ext).to_string())
        .collect()
}

/// Whether the host GStreamer stack can create `autoaudiosink`, which WebKitGTK
/// needs for in-webview video playback (#313). The Linux AppImage ships no
/// GStreamer of its own, so when the host lacks the element WebKitGTK crashes
/// its WebProcess on a NULL element instead of degrading gracefully. Report
/// "unavailable" only when the probe positively confirms the element is
/// missing; if the probe tool itself is absent, keep current behavior.
#[tauri::command]
pub fn check_gstreamer_available() -> bool {
    use std::sync::OnceLock;
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(probe_gstreamer_available)
}

fn probe_gstreamer_available() -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    match Command::new("gst-inspect-1.0")
        .args(["autoaudiosink"])
        .env("LC_ALL", "C")
        .stdout(std::process::Stdio::null())
        .output()
    {
        Ok(output) => !gstreamer_element_missing(output.status.code(), &output.stderr),
        Err(_) => true,
    }
}

fn gstreamer_element_missing(exit_code: Option<i32>, stderr: &[u8]) -> bool {
    exit_code.is_some_and(|code| code != 0)
        && String::from_utf8_lossy(stderr).lines().any(|line|
            line.trim() == "No such element or plugin 'autoaudiosink'")
}

#[cfg(test)]
mod gstreamer_probe_tests {
    use super::gstreamer_element_missing;

    #[test]
    fn only_explicit_missing_element_disables_preview() {
        let missing = b"No such element or plugin 'autoaudiosink'\n";
        assert!(gstreamer_element_missing(Some(255), missing));
        assert!(!gstreamer_element_missing(Some(0), missing));
        assert!(!gstreamer_element_missing(None, missing));
        assert!(!gstreamer_element_missing(Some(127), b"error while loading shared libraries"));
        assert!(!gstreamer_element_missing(Some(1), b"unknown failure"));
    }
}

/// set last selected item index
#[tauri::command]
pub async fn set_last_selected_item_index(index: i64) -> Result<(), String> {
    run_command(move || t_config::update_app_config(|config| {
        config.last_selected_item_index = index;
        Ok(())
    })).await
}

#[tauri::command]
pub fn get_db_storage_dir() -> Result<String, String> {
    t_storage::get_db_storage_dir()
}

#[tauri::command]
pub fn is_using_custom_db_storage() -> Result<bool, String> {
    t_storage::is_using_custom_db_storage()
}

fn ensure_db_storage_change_allowed(
    status_state: &State<t_face::FaceIndexingStatus>,
) -> Result<(), String> {

    let is_library_indexing = t_config::get_current_library_state()
        .map(|state| state.index.status == 1)
        .unwrap_or(false);
    if is_library_indexing {
        return Err(
            "Cannot change database storage while library indexing is running.".to_string(),
        );
    }

    if *status_state.0.lock().unwrap() {
        return Err("Cannot change database storage while face indexing is running.".to_string());
    }

    if t_sqlite::has_active_thumb_background_tasks() {
        return Err(
            "Cannot change database storage while thumbnails are still being generated."
                .to_string(),
        );
    }

    Ok(())
}

#[tauri::command]
pub async fn change_db_storage_dir(new_dir: String, app: tauri::AppHandle) -> Result<String, String> {
    move_storage(Some(new_dir), app).await
}

#[tauri::command]
pub async fn reset_db_storage_dir(app: tauri::AppHandle) -> Result<String, String> {
    move_storage(None, app).await
}

async fn move_storage(dir: Option<String>, app: tauri::AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let guard = t_storage::DbMigrationGuard::acquire()?;
        ensure_db_storage_change_allowed(&app.state::<t_face::FaceIndexingStatus>())?;
        cancel_plain_search();
        crate::t_search::clear_plain_search_cache();
        t_utils::stop_folder_mtime_sync();
        let result = t_storage::relocate_storage(dir.as_deref());
        drop(guard);
        if result.is_ok() { revalidate_db_after_path_change(); }
        t_utils::start_folder_mtime_sync(app);
        result
    }).await.map_err(|e| e.to_string())?
}

/// The db file moved to a new path without going through switch_library, so drop stale pooled
/// connections and re-evaluate the corruption mark for the new current path (create_db clears or
/// re-sets it and re-runs migrations). Errors are logged, not propagated: the move already
/// succeeded and the command's contract returns the new directory.
fn revalidate_db_after_path_change() {
    t_sqlite::clear_conn_pool();
    if let Err(e) = t_sqlite::create_db() {
        eprintln!("db storage dir changed: post-move create_db failed: {}", e);
    }
}

/// Startup integrity check result for the selected library.
#[tauri::command]
pub async fn is_database_corrupted() -> bool {
    t_sqlite::is_database_corrupted()
}

/// get library statistics
#[tauri::command]
pub async fn get_library_info(id: String) -> Result<LibraryInfo, String> {
    tauri::async_runtime::spawn_blocking(move || t_config::get_library_info(&id))
        .await
        .map_err(|e| format!("Failed to join library info task: {}", e))?
}

/// save library state
#[tauri::command]
pub async fn save_library_state(id: String, state: LibraryState) -> Result<(), String> {
    run_command(move || t_config::save_library_state(&id, state)).await
}

/// get library state
#[tauri::command]
pub async fn get_library_state(id: &str) -> Result<LibraryState, String> {
    t_config::get_library_state(id)
}

/// get current library state
#[tauri::command]
pub async fn get_current_library_state() -> Result<LibraryState, String> {
    t_config::get_current_library_state()
}

// album

/// get all albums
#[tauri::command]
pub async fn get_all_albums(refresh_accessibility: bool) -> Result<Vec<Album>, String> {
    // Best-effort: repair stale covers so the album list never renders a
    // broken thumbnail.
    let albums = Album::get_all_albums()
        .map_err(|e| format!("Error while getting all albums: {}", e))?;
    for album in &albums {
        if let Some(album_id) = album.id {
            let _ = Album::auto_set_cover(album_id);
        }
    }

    // Reload to reflect any repaired covers.
    let mut albums = Album::get_all_albums()
        .map_err(|e| format!("Error while getting all albums: {}", e))?;
    if refresh_accessibility {
        t_utils::refresh_all_album_accessibility(&mut albums);
    } else {
        for album in &mut albums {
            t_utils::apply_album_accessibility(album);
        }
    }
    Ok(albums)
}

/// Get the indexed folder records used by the album sidebar search.
#[tauri::command]
pub async fn get_all_album_folders() -> Result<Vec<AFolder>, String> {
    let albums = Album::get_all_albums()?;
    Ok(AFolder::get_all()?.into_iter().filter(|folder| albums.iter()
        .find(|album| album.id == Some(folder.album_id))
        .is_some_and(|album| !album.excludes_path(std::path::Path::new(&folder.path)))).collect())
}

/// get one album
#[tauri::command]
pub async fn get_album(album_id: i64) -> Result<Album, String> {
    let mut album = Album::get_album_by_id(album_id)
        .map_err(|e| format!("Error while getting one album: {}", e))?;
    t_utils::apply_album_accessibility(&mut album);
    Ok(album)
}

/// Recheck one album root when the user selects that album or one of its folders.
#[tauri::command]
pub async fn check_album_accessibility(album_id: i64) -> Result<bool, String> {
    run_command(move || {
        let mut album = Album::get_album_by_id(album_id)
            .map_err(|e| format!("Error while checking album accessibility: {}", e))?;
        t_utils::refresh_album_accessibility(&mut album);
        Ok(album.is_accessible)
    }).await
}

/// recount files for an album and return updated album
#[tauri::command]
pub async fn recount_album(album_id: i64) -> Result<Album, String> {
    run_command(move || {
        Album::recount_album(album_id).map_err(|e| format!("Error while recounting album: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_album_visible_counts() -> Result<HashMap<i64, i64>, String> {
    let mut trace = crate::t_protocol::ThumbnailTrace::new(0, "query_album_visible_counts");
    let result = Album::get_visible_counts()
        .map_err(|e| format!("Error while getting album visible counts: {}", e));
    trace.mark("done", 0);
    result
}

/// add an album
#[tauri::command]
pub async fn add_album(app_handle: tauri::AppHandle, folder_path: String, name: String, description: String,
    file_types: i64, small_image_filter: i64, excluded_folders: Vec<String>) -> Result<Album, String> {
    run_command(move || {
        let folder_path = folder_path.as_str();
        t_utils::authorize_directory_scope(&app_handle, folder_path).map_err(|e| {
            format!(
                "Error while authorizing album folder '{}': {}",
                folder_path, e
            )
        })?;

        let album = Album::add_album_to_db(folder_path)?;
        let id = album.id.ok_or("New album has no id")?;
        if let Err(error) = Album::edit(id, &name, &description, file_types, small_image_filter, &excluded_folders) {
            let _ = Album::delete_from_db(id);
            return Err(error);
        }
        Album::get_album_by_id(id)
    }).await
}

/// edit an album
#[tauri::command]
pub async fn edit_album(state: State<'_, IndexCancellation>, id: i64, name: String, description: String,
    file_types: i64, small_image_filter: i64, excluded_folders: Vec<String>) -> Result<usize, String> {
    // Block new scans/syncs, then finish cancellation before changing the scope
    // used by the running scan's sweep.
    let old = Album::get_album_by_id(id)?;
    let scope_changed = old.file_types != file_types || old.excluded_folders != excluded_folders
        || old.small_image_filter != small_image_filter;
    let _scope_guard = scope_changed.then(|| t_utils::AlbumRemovalGuard::acquire(id));
    if scope_changed {
        state.0.lock().unwrap().insert(id, true);
        t_utils::wait_for_album_scan_end(id).await?;
    }
    let lock = t_utils::album_sync_lock(id);
    let _guard = lock.lock().map_err(|_| "Album sync lock poisoned".to_string())?;
    Album::edit(id, &name, &description, file_types, small_image_filter, &excluded_folders)
}

#[tauri::command]
pub async fn list_album_subfolders(path: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(path).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                names.push(entry.file_name().to_string_lossy().to_string());
            }
        }
        names.sort_by_key(|name| name.to_lowercase());
        Ok(names)
    }).await.map_err(|e| e.to_string())?
}

/// remove an album
#[tauri::command]
pub async fn remove_album(state: State<'_, IndexCancellation>, id: i64) -> Result<usize, String> {
    let album = Album::get_all_albums()?.into_iter().find(|a| a.id == Some(id))
        .ok_or("Folder is not in LapCasa")?;
    crate::t_folder_rules::set_folder_rule(state, album.path, Some(crate::t_folder_rules::MODE_EXCLUDE.into())).await?;
    Ok(1)
}

#[tauri::command]
pub fn reorder_albums(items: Vec<AlbumDisplayOrder>) -> Result<usize, String> {
    Album::reorder_display_order(items).map_err(|e| format!("Error while reordering albums: {}", e))
}

/// set album cover
#[tauri::command]
pub fn set_album_cover(id: i64, file_id: i64) -> Result<usize, String> {
    Album::update_column(id, "cover_file_id", &file_id)
        .map_err(|e| format!("Error while setting album cover: {}", e))
}

/// index album
#[tauri::command]
pub fn index_album(
    app_handle: tauri::AppHandle,
    state: State<IndexCancellation>,
    album_id: i64,
    thumbnail_size: u32,
    raw_thumbnail_source: String,
    skip_file_path: Option<String>,
    group_raw_jpeg_pairs: bool,
    manual: Option<bool>,
) -> Result<(), String> {
    let generation = INDEX_CANCEL_GENERATION.load(std::sync::atomic::Ordering::Acquire);
    if !t_advanced_ai::background_enabled() && manual != Some(true) {
        return Err("Enable Process library in background to scan albums".to_string());
    }
    // Reset cancellation flag
    state.0.lock().unwrap().insert(album_id, false);
    let cancellation_token = state.0.clone();

    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = tauri::async_runtime::block_on(t_utils::index_album_worker(
            &app_handle,
            move || INDEX_CANCEL_GENERATION.load(std::sync::atomic::Ordering::Acquire) != generation
                || cancellation_token.lock().map(|flags| flags.get(&album_id) == Some(&true)).unwrap_or(true),
            album_id,
            thumbnail_size,
            raw_thumbnail_source == "embedded",
            skip_file_path,
            group_raw_jpeg_pairs,
        )) {
            eprintln!("Error indexing album {}: {}", album_id, e);
            // End a failed scan from the UI's point of view, so it can never leave
            // the album queue stuck on this album. A duplicate request for an
            // album that is still scanning is not a failure: that scan reports.
            if !e.contains("is already being scanned") { let _ = app_handle.emit("index_finished", serde_json::json!({
                "album_id": album_id, "phase": "complete", "indexed": 0, "processed": 0,
                "search_ready": 0, "total": 0, "search_total": 0, "skipped": 0, "skipped_size": 0,
                "failed": 1, "failed_size": 0, "scan_total": 0, "scan_total_size": 0,
            })); }
        }
    });
    Ok(())
}

/// cancel indexing
#[tauri::command]
pub fn cancel_indexing(state: State<IndexCancellation>, album_id: i64) -> Result<(), String> {
    state.0.lock().unwrap().insert(album_id, true);
    Ok(())
}

#[tauri::command]
pub fn get_index_recovery_info() -> Option<crate::t_utils::IndexRecoveryInfo> {
    crate::t_utils::read_index_trace()
}

#[tauri::command]
pub fn clear_index_recovery_info() -> Result<(), String> {
    t_utils::clear_index_trace();
    Ok(())
}

// folder

fn find_renamed_sibling_folder(
    album_id: i64,
    folder_path: &str,
) -> Result<Option<String>, String> {
    let Some(inode) = AFolder::get_inode(album_id, folder_path)? else {
        return Ok(None);
    };
    if inode == 0 {
        return Ok(None);
    }
    let Some(parent) = Path::new(folder_path).parent() else {
        return Ok(None);
    };
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(_) => return Ok(None),
    };

    for entry in entries.flatten() {
        if t_utils::is_fs_entry_hidden(&entry) || !entry.file_type().is_ok_and(|file_type| file_type.is_dir()) {
            continue;
        }
        let path = entry.path().to_string_lossy().to_string();
        if t_utils::FileInfo::new(&path)
            .ok()
            .is_some_and(|info| info.inode as i64 == inode)
        {
            return Ok(Some(path));
        }
    }

    Ok(None)
}

// click to select a sub-folder under an album
#[tauri::command]
pub async fn select_folder(
    app_handle: tauri::AppHandle,
    album_id: i64,
    folder_path: String,
) -> Result<AFolder, String> {
    run_command(move || {
        let folder_path = folder_path.as_str();
        if !t_utils::directory_accessible(folder_path) {
            if let Some(renamed_path) = find_renamed_sibling_folder(album_id, folder_path)? {
                t_utils::authorize_directory_scope(&app_handle, &renamed_path).map_err(|e| {
                    format!("Error while authorizing folder '{}': {}", renamed_path, e)
                })?;
                let inode = t_utils::FileInfo::new(&renamed_path)
                    .ok()
                    .map(|info| info.inode as i64)
                    .filter(|inode| *inode != 0);
                AFolder::migrate_path_by_inode(album_id, &renamed_path, inode)?;
                return AFolder::fetch(&renamed_path)?.ok_or_else(|| {
                    format!("Renamed folder missing from DB: {}", renamed_path)
                });
            }

            if let Some(folder) = AFolder::fetch(folder_path)? {
                if folder.album_id == album_id {
                    return Ok(folder);
                }
            }
        }

        t_utils::authorize_directory_scope(&app_handle, folder_path)
            .map_err(|e| format!("Error while authorizing folder '{}': {}", folder_path, e))?;

        AFolder::add_to_db(album_id, folder_path)
            .map_err(|e| format!("Error while adding folder to DB: {}", e))
    }).await
}

async fn run_command<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|error| error.to_string())?
}

#[tokio::test(flavor = "current_thread")]
async fn blocking_command_runs_off_executor_and_preserves_errors() {
    let caller = std::thread::current().id();
    assert_ne!(caller, run_command(|| Ok(std::thread::current().id())).await.unwrap());
    assert_eq!(run_command(|| Err::<(), _>("read failed".into())).await.unwrap_err(), "read failed");
}

/// fetch folder and build a FileNode
#[tauri::command]
pub async fn fetch_folder(
    path: String,
    is_recursive: bool,
    sort: i64,
) -> Result<t_utils::FileNode, String> {
    run_command(move || {
        let path = path.as_str();
        t_utils::FileNode::build_nodes(path, is_recursive, sort)
    }).await
}

/// count all files in a folder (include all sub-folders)
#[tauri::command]
pub async fn count_folder(path: String, file_types: Option<i64>, excluded_folders: Option<Vec<String>>, small_image_filter: Option<i64>) -> Result<(u64, u64, u64, u64, u64, u64, u64), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !t_utils::directory_accessible(&path) {
            return Err("Folder is unavailable".to_string());
        }
        Ok(if file_types.is_none() && excluded_folders.is_none() && small_image_filter.is_none() {
            t_utils::count_folder_files(&path)
        } else {
            t_utils::count_folder_files_filtered(&path, file_types.unwrap_or(7), &excluded_folders.unwrap_or_default(), small_image_filter.unwrap_or(0))
        })
    })
        .await
        .map_err(|e| format!("Failed to count folder: {}", e))?
}

/// create a new folder
#[tauri::command]
pub fn create_folder(path: &str, folder_name: &str) -> Option<String> {
    let folder_path = t_utils::get_file_path(path, folder_name);
    t_utils::create_new_folder(&folder_path)
}

/// rename a folder
#[tauri::command]
pub async fn rename_folder(folder_path: String, new_folder_name: String) -> Result<String, String> {
    run_command(move || {
        let folder_path = folder_path.as_str();
        let new_folder_name = new_folder_name.as_str();
        let new_path = t_utils::rename_folder(folder_path, new_folder_name)
            .ok_or_else(|| format!("Could not rename {folder_path} to {new_folder_name}"))?;
        if let Err(error) = Album::rename_root_folder(folder_path, &new_path) {
            std::fs::rename(&new_path, folder_path).map_err(|rollback| {
                format!("Catalogue rename failed: {error}. Restoring {new_path} to {folder_path} failed: {rollback}")
            })?;
            return Err(error);
        }
        Ok(new_path)
    }).await
}

/// move a folder
#[tauri::command]
pub async fn move_folder(
    folder_path: String,
    new_album_id: i64,
    new_folder_path: String,
    conflict_policy: String,
) -> Result<String, String> {
    run_command(move || move_folder_blocking(&folder_path, new_album_id, &new_folder_path, &conflict_policy)).await
}

fn move_folder_blocking(
    folder_path: &str,
    new_album_id: i64,
    new_folder_path: &str,
    conflict_policy: &str,
) -> Result<String, String> {
    let old_album_id = AFolder::fetch(folder_path)?.map(|folder| folder.album_id);
    let moved_thumb_keys = if old_album_id.is_some_and(|album_id| album_id != new_album_id) {
        AThumb::get_thumb_keys_in_subtree(folder_path)?
    } else {
        Vec::new()
    };
    let transfer = t_utils::move_folder_with_policy(
        folder_path,
        new_folder_path,
        t_utils::FileConflictPolicy::from_str(conflict_policy),
    )?;
    let new_path = transfer.path.clone();
    let db_result = if conflict_policy == "replace" {
        AFolder::replace_moved_folder(folder_path, new_album_id, &new_path)
    } else {
        AFolder::move_folder(folder_path, new_album_id, &new_path)
    };
    if let Err(error) = db_result {
        let rollback_error = transfer.rollback_move(Path::new(folder_path)).err();
        return Err(match rollback_error {
            Some(rollback_error) => format!(
                "Error while moving folder in DB: {}; rollback also failed: {}",
                error, rollback_error
            ),
            None => format!("Error while moving folder in DB: {}", error),
        });
    }
    if let Some(old_album_id) = old_album_id {
        AThumb::relocate_for_thumb_keys(&moved_thumb_keys, old_album_id, new_album_id);
    }
    transfer.finalize()
}

/// move a folder outside the library and remove its database records
#[tauri::command]
pub async fn move_folder_outside_library(
    folder_path: String,
    new_folder_path: String,
    conflict_policy: String,
) -> Result<String, String> {
    run_command(move || {
        let folder_path = folder_path.as_str();
        let new_folder_path = new_folder_path.as_str();
        let conflict_policy = conflict_policy.as_str();
        let transfer = t_utils::move_folder_with_policy(
            folder_path,
            new_folder_path,
            t_utils::FileConflictPolicy::from_str(conflict_policy),
        )?;

        if let Err(error) = AFolder::delete_folder(folder_path) {
            let rollback_error = transfer.rollback_move(Path::new(folder_path)).err();
            return Err(match rollback_error {
                Some(rollback_error) => format!(
                    "Error while removing folder from DB: {}; rollback also failed: {}",
                    error, rollback_error
                ),
                None => format!("Error while removing folder from DB: {}", error),
            });
        }

        transfer.finalize()
    }).await
}

/// copy a folder
#[tauri::command]
pub async fn copy_folder(
    folder_path: String,
    new_folder_path: String,
    new_album_id: i64,
    conflict_policy: String,
) -> Result<String, String> {
    run_command(move || copy_folder_blocking(&folder_path, &new_folder_path, new_album_id, &conflict_policy)).await
}

fn copy_folder_blocking(
    folder_path: &str,
    new_folder_path: &str,
    new_album_id: i64,
    conflict_policy: &str,
) -> Result<String, String> {
    let transfer = t_utils::copy_folder_with_policy(
        folder_path,
        new_folder_path,
        t_utils::FileConflictPolicy::from_str(conflict_policy),
    )?;
    let new_path = transfer.path.clone();
    if new_album_id > 0 {
        let db_result = if conflict_policy == "replace" {
            AFolder::replace_copied_folder(new_album_id, &new_path)
        } else {
            AFolder::add_to_db(new_album_id, &new_path)
        };
        if let Err(error) = db_result {
            let rollback_error = transfer.rollback_copy().err();
            return Err(match rollback_error {
                Some(rollback_error) => format!(
                    "Error while adding copied folder to DB: {}; rollback also failed: {}",
                    error, rollback_error
                ),
                None => format!("Error while adding copied folder to DB: {}", error),
            });
        }
    }
    transfer.finalize()
}

/// delete a folder (move to trash)
#[tauri::command]
pub async fn delete_folder(folder_path: String) -> Result<usize, String> {
    run_command(move || {
        let folder_path = folder_path.as_str();
        // trash the folder
        t_utils::trash_path(folder_path)?;

        // delete the folder and all children from db
        AFolder::delete_folder(folder_path)
            .map_err(|e| format!("Error while deleting folder from DB: {}", e))
    }).await
}

/// permanently delete a folder (skip trash)
#[tauri::command]
pub async fn delete_folder_permanently(folder_path: String) -> Result<usize, String> {
    run_command(move || {
        let folder_path = folder_path.as_str();
        t_utils::delete_folder_permanently(folder_path)?;

        AFolder::delete_folder(folder_path)
            .map_err(|e| format!("Error while deleting folder from DB: {}", e))
    }).await
}

/// reveal a file or folder in the file explorer (or finder)
#[tauri::command]
pub fn reveal_path(path: &str) -> Result<(), String> {
    t_utils::reveal_path(path)
}

/// Open a web link or compose a message in the user's default application.
#[tauri::command]
pub fn open_external_url(url: &str) -> Result<(), String> {
    let parsed = tauri::Url::parse(url).map_err(|_| "Invalid external URL".to_owned())?;
    if !matches!(parsed.scheme(), "https" | "mailto") {
        return Err("External links must use https or mailto".to_owned());
    }
    opener::open(parsed.as_str()).map_err(|e| e.to_string())
}

/// Set a displayable photo as the desktop wallpaper using the operating
/// system's default layout. A RAW+JPEG pair supplies its JPEG/HEIC companion.
#[tauri::command]
pub async fn set_desktop_wallpaper(
    _app_handle: AppHandle,
    file_path: &str,
    companion_path: Option<String>,
) -> Result<(), String> {
    let source_path = companion_path
        .filter(|path| !path.trim().is_empty() && Path::new(path).is_file())
        .unwrap_or_else(|| file_path.to_string());
    if !Path::new(&source_path).is_file() {
        return Err("Wallpaper source file does not exist".to_string());
    }

    #[cfg(target_os = "macos")]
    {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        app_handle
            .run_on_main_thread(move || {
                use objc2::MainThreadMarker;
                use objc2::runtime::AnyObject;
                use objc2_app_kit::{NSScreen, NSWorkspace, NSWorkspaceDesktopImageOptionKey};
                use objc2_foundation::{NSDictionary, NSString, NSURL};

                let result = (|| {
                    let main_thread = MainThreadMarker::new().ok_or_else(|| {
                        "macOS wallpaper updates must run on the main thread".to_string()
                    })?;
                    let screen = NSScreen::mainScreen(main_thread)
                        .ok_or_else(|| "macOS could not find the primary display".to_string())?;
                    let path = NSString::from_str(&source_path);
                    let url = NSURL::fileURLWithPath(&path);
                    let options: objc2::rc::Retained<
                        NSDictionary<NSWorkspaceDesktopImageOptionKey, AnyObject>,
                    > = NSDictionary::new();
                    unsafe {
                        NSWorkspace::sharedWorkspace()
                            .setDesktopImageURL_forScreen_options_error(&url, &screen, &options)
                    }
                    .map_err(|error| {
                        format!(
                            "macOS could not set the desktop wallpaper: {}",
                            error.localizedDescription()
                        )
                    })
                })();
                let _ = sender.send(result);
            })
            .map_err(|error| format!("Failed to schedule macOS wallpaper update: {error}"))?;
        receiver
            .await
            .map_err(|_| "macOS wallpaper update was cancelled".to_string())??;
    }

    #[cfg(target_os = "windows")]
    {
        use windows::core::HSTRING;
        use windows::Win32::System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        };
        use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};

        let (sender, receiver) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let result = (|| unsafe {
                // `CoInitializeEx` returns an HRESULT (rather than a Result) in
                // windows 0.61, so convert it before attaching application context.
                CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                    .ok()
                    .map_err(|error| format!("Failed to initialize Windows COM: {error}"))?;
                let update = (|| {
                    let wallpaper: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)
                        .map_err(|error| format!("Windows desktop wallpaper service is unavailable: {error}"))?;
                    let monitor_count = wallpaper.GetMonitorDevicePathCount()
                        .map_err(|error| format!("Failed to enumerate Windows displays: {error}"))?;
                    let primary_monitor = (0..monitor_count)
                        .find_map(|index| {
                            let monitor = wallpaper.GetMonitorDevicePathAt(index).ok()?;
                            let monitor_id = monitor.to_hstring();
                            CoTaskMemFree(Some(monitor.0 as *const std::ffi::c_void));
                            let rect = wallpaper.GetMonitorRECT(&monitor_id).ok()?;
                            (rect.left <= 0 && rect.right > 0 && rect.top <= 0 && rect.bottom > 0)
                                .then_some(monitor_id)
                        })
                        .ok_or_else(|| "Windows could not find the primary display".to_string())?;
                    let path = HSTRING::from(source_path);
                    wallpaper.SetWallpaper(&primary_monitor, &path)
                        .map_err(|error| format!("Windows could not set the desktop wallpaper: {error}"))
                })();
                CoUninitialize();
                update
            })();
            let _ = sender.send(result);
        });
        receiver.await.map_err(|_| "Windows wallpaper update was cancelled".to_string())??;
    }

    #[cfg(target_os = "linux")]
    {
        use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};

        const URI_PATH_ENCODE_SET: &AsciiSet = &CONTROLS
            .add(b' ')
            .add(b'"')
            .add(b'#')
            .add(b'%')
            .add(b'<')
            .add(b'>')
            .add(b'?')
            .add(b'[')
            .add(b'\\')
            .add(b']')
            .add(b'^')
            .add(b'`')
            .add(b'{')
            .add(b'|')
            .add(b'}');

        let file_uri = format!("file://{}", utf8_percent_encode(&source_path, URI_PATH_ENCODE_SET));
        let set_key = |key: &str| Command::new("gsettings")
            .args(["set", "org.gnome.desktop.background", key, &file_uri])
            .output();
        let output = set_key("picture-uri")
            .map_err(|error| format!("Failed to start GNOME wallpaper service: {error}"))?;
        if !output.status.success() {
            return Err(
                "This Linux desktop environment does not support setting wallpapers from Lap"
                    .to_string(),
            );
        }
        // GNOME 42+ can use a separate dark wallpaper. Older schemas simply
        // reject this key, which is safe to ignore after picture-uri succeeds.
        let _ = set_key("picture-uri-dark");
    }

    Ok(())
}

#[tauri::command]
pub fn get_external_app_display_name(app_path: &str) -> Result<String, String> {
    t_utils::get_external_app_display_name(app_path)
}

/// The native picker is the only way to add a launcher to the backend allowlist.
#[tauri::command]
pub async fn choose_external_app(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    run_command(move || {
        let picker = app.dialog().file();
        #[cfg(target_os = "macos")]
        let picker = picker.set_directory("/Applications").add_filter("Applications", &["app"]);
        #[cfg(windows)]
        let picker = picker.add_filter("Applications", &["exe"]);
        let Some(selected) = picker.blocking_pick_file() else { return Ok(None) };
        let path = selected.into_path().map_err(|e| e.to_string())?;
        let canonical = path.canonicalize().map_err(|e| e.to_string())?;
        t_config::update_app_config(|config| {
            config.external_app_paths.insert(path.clone(), canonical);
            Ok(())
        })?;
        Ok(Some(path.to_string_lossy().into_owned()))
    }).await
}

#[tauri::command]
pub fn forget_external_app(app_path: String) -> Result<(), String> {
    let path = PathBuf::from(app_path);
    t_config::update_app_config(|config| {
        config.external_app_paths.remove(&path);
        Ok(())
    })
}

/// open a file with a specific external application
#[tauri::command]
pub fn open_file_with_app(file_path: &str, app_path: &str) -> Result<(), String> {
    open_files_with_app(vec![file_path.to_string()], app_path)
}

fn configured_external_app(config: &AppConfig, selected: &Path) -> Result<PathBuf, String> {
    let registered = config.external_app_paths.get(selected)
        .ok_or("Select this application again in Settings > External apps before opening files.")?;
    let canonical = selected.canonicalize().map_err(|e| e.to_string())?;
    if &canonical != registered { return Err("External application path changed. Select it again in Settings.".into()); }
    Ok(canonical)
}

#[test]
fn external_launcher_requires_a_registered_native_selection() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("editor");
    std::fs::write(&app, []).unwrap();
    let mut config = AppConfig::default();
    assert!(configured_external_app(&config, &app).is_err());
    let canonical = app.canonicalize().unwrap();
    config.external_app_paths.insert(app.clone(), canonical.clone());
    assert_eq!(configured_external_app(&config, &app).unwrap(), canonical);
    config.external_app_paths.insert(app.clone(), dir.path().join("other"));
    assert!(configured_external_app(&config, &app).is_err());
}

/// open one or more files with a specific external application
#[tauri::command]
pub fn open_files_with_app(file_paths: Vec<String>, app_path: &str) -> Result<(), String> {
    let file_paths: Vec<String> = file_paths.into_iter().filter(|p| !p.is_empty()).collect();

    if file_paths.is_empty() || app_path.is_empty() {
        return Err("Missing file path or app path".to_string());
    }
    let app_path = configured_external_app(&t_config::load_app_config()?, Path::new(app_path))?;
    if file_paths.iter().any(|p| !Path::new(p).is_absolute() || !Path::new(p).is_file()) {
        return Err("Choose existing files by absolute path.".into());
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-a")
            .arg(app_path)
            .args(&file_paths)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "macos"))]
    {
        Command::new(app_path)
            .args(&file_paths)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Picasa's Adjust Date and Time (LAP-049): `anchor_file_id` gets `new_taken_date` (Unix seconds) and
/// every other file in `file_ids` moves by the same amount. Library only; the files are not touched.
#[tauri::command]
pub fn adjust_files_taken_date(file_ids: Vec<i64>, anchor_file_id: i64, new_taken_date: i64) -> Result<usize, String> {
    AFile::shift_taken_dates(&file_ids, anchor_file_id, new_taken_date)
}

/// Picasa's Geotag / Clear Geotags (LAP-049): the files at `latitude`, `longitude` (with an
/// optional place name), or with no coordinates their geotags cleared. Library only.
#[tauri::command]
pub fn set_files_location(file_ids: Vec<i64>, latitude: Option<f64>, longitude: Option<f64>, location_name: Option<String>) -> Result<usize, String> {
    AFile::set_location(&file_ids, latitude, longitude, location_name.as_deref())
}

/// Picasa's Create Picture Collage (LAP-049): `layout` "grid" (Contact Sheet) or "mosaic"; the
/// collage is saved beside the first photo and added to the library. Returns its path.
#[tauri::command]
pub async fn create_picture_collage(file_ids: Vec<i64>, layout: String, width: u32, height: u32, spacing: u32, bg_color: String, include_captions: bool) -> Result<String, String> {
    crate::t_collage::create(file_ids, &layout, width, height, spacing, &bg_color, include_captions).await
}

/// Tools > Make a Poster (LAP-049): the photo, as shown, enlarged and cut into grid_cols x
/// grid_rows JPEG tiles with overlap_px of overlap. Returns the tiles' paths.
#[tauri::command]
pub async fn create_poster_tiles(file_id: i64, grid_cols: u32, grid_rows: u32, overlap_px: u32) -> Result<Vec<String>, String> {
    crate::t_collage::create_poster(file_id, grid_cols, grid_rows, overlap_px).await
}

/// File > Export Picture to Folder (LAP-049): each photo as LapCasa shows it (its saved edits,
/// auto-enhance or view rotation), its longest edge brought down to max_dimension when it is
/// larger (never enlarged), saved as <its name>.jpg at JPEG `quality` in dest_folder. The folder is
/// created when missing and no existing file is overwritten: a taken name becomes "<name> (2).jpg".
/// Returns the exported files' paths.
#[tauri::command]
pub async fn export_pictures_to_folder(file_ids: Vec<i64>, dest_folder: String, max_dimension: Option<u32>, quality: u8) -> Result<Vec<String>, String> {
    let dest = PathBuf::from(dest_folder.trim());
    if !dest.is_absolute() { return Err("Choose a folder to export to".to_string()); }
    std::fs::create_dir_all(&dest).map_err(|e| format!("Could not create {}: {e}", dest.display()))?;
    let quality = quality.clamp(1, 100);
    let mut taken = std::collections::HashSet::new();
    let (mut exported, mut failed) = (Vec::new(), None);
    for file_id in file_ids {
        let Some(file) = AFile::get_file_info(file_id)? else { continue };
        if !matches!(file.file_type, Some(1) | Some(3)) { continue; }
        let img = match crate::t_edit_recipe::image_as_shown(file_id).await {
            Ok(img) => img,
            Err(e) => { failed.get_or_insert(format!("{}: {e}", file.name)); continue; }
        };
        let name = unique_jpg_name(&file.name, &mut taken, |n| dest.join(n).exists());
        let jpeg = tauri::async_runtime::spawn_blocking(move || {
            let img = match max_dimension.and_then(|m| fit_within(img.width(), img.height(), m)) {
                Some((w, h)) => img.resize_exact(w, h, image::imageops::FilterType::Lanczos3),
                None => img,
            };
            crate::t_jpeg::encode_rgb8(&img.to_rgb8(), quality)
        }).await.map_err(|e| e.to_string())??;
        let path = dest.join(name);
        std::fs::write(&path, jpeg).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
        exported.push(path.to_string_lossy().into_owned());
    }
    if exported.is_empty() { return Err(failed.unwrap_or_else(|| "No photos to export".to_string())); }
    Ok(exported)
}

/// The size a w x h photo is brought down to so its longest edge is `max`; None when it already fits.
fn fit_within(w: u32, h: u32, max: u32) -> Option<(u32, u32)> {
    let long = w.max(h);
    if max == 0 || long <= max { return None; }
    let scale = max as f64 / long as f64;
    Some((((w as f64 * scale).round() as u32).max(1), ((h as f64 * scale).round() as u32).max(1)))
}

// Open selected photos in the user's default email app. The app supplies no
// sender or recipient, and always requires the mail client's review dialog.
#[tauri::command]
pub async fn email_files_draft(file_ids: Vec<i64>) -> Result<bool, String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let dir = std::env::temp_dir().join("lapcasa-email").join(stamp.to_string());
    let mut attachments = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for file_id in file_ids {
        let Some(file) = AFile::get_file_info(file_id)? else { continue };
        let Some(path) = file.file_path.clone().filter(|p| !p.is_empty()) else { continue };
        match crate::t_edit_recipe::render_for_export(file_id).await? {
            Some(jpeg) => {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let rendered = dir.join(email_attachment_name(&file.name, &mut taken));
                std::fs::write(&rendered, jpeg).map_err(|e| e.to_string())?;
                attachments.push(rendered.to_string_lossy().into_owned());
            }
            None => attachments.push(path),
        }
    }
    if attachments.is_empty() {
        return Err("No files to email".to_string());
    }
    // Use a dedicated STA thread; the modal composer owns its attachments until
    // it returns. Never launch the user's mail app as part of automated tests.
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || { let _ = sender.send(crate::t_email::compose(&attachments)); });
    let result = receiver.await.map_err(|e| e.to_string())?;

    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// A rendered attachment's file name: the photo's own name as a .jpg, numbered when two photos in
/// one draft share a name ("IMG_0001.jpg", "IMG_0001 (2).jpg").
fn email_attachment_name(name: &str, taken: &mut std::collections::HashSet<String>) -> String {
    unique_jpg_name(name, taken, |_| false)
}

/// "<stem>.jpg" for a photo named `name`, or "<stem> (2).jpg" and so on when that name is already
/// `taken` in this batch (case-insensitively) or `exists` says it is already on disk.
fn unique_jpg_name(name: &str, taken: &mut std::collections::HashSet<String>, exists: impl Fn(&str) -> bool) -> String {
    let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
        .unwrap_or_else(|| "photo".to_string());
    let mut candidate = format!("{stem}.jpg");
    let mut n = 2;
    while !taken.insert(candidate.to_lowercase()) || exists(&candidate) {
        candidate = format!("{stem} ({n}).jpg");
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod email_attachment_tests {
    use super::email_attachment_name;

    #[test]
    fn rendered_attachments_keep_the_photo_name_as_jpg_and_never_collide() {
        let mut taken = std::collections::HashSet::new();
        assert_eq!(email_attachment_name("IMG_0001.JPG", &mut taken), "IMG_0001.jpg");
        assert_eq!(email_attachment_name("img_0001.png", &mut taken), "img_0001 (2).jpg");
        assert_eq!(email_attachment_name("IMG_0001.heic", &mut taken), "IMG_0001 (3).jpg");
        assert_eq!(email_attachment_name("holiday.nef", &mut taken), "holiday.jpg");
        assert_eq!(email_attachment_name("", &mut taken), "photo.jpg");
    }

    #[test]
    fn export_names_skip_files_already_in_the_folder() {
        let mut taken = std::collections::HashSet::new();
        let on_disk = ["IMG_0001.jpg", "IMG_0001 (2).jpg"];
        let exists = |n: &str| on_disk.iter().any(|d| d.eq_ignore_ascii_case(n));
        assert_eq!(super::unique_jpg_name("IMG_0001.JPG", &mut taken, exists), "IMG_0001 (3).jpg");
        assert_eq!(super::unique_jpg_name("img_0001.png", &mut taken, exists), "img_0001 (4).jpg");
        assert_eq!(super::unique_jpg_name("beach.jpg", &mut taken, exists), "beach.jpg");
    }

    #[test]
    fn export_downscales_the_longest_edge_and_never_enlarges() {
        assert_eq!(super::fit_within(4000, 3000, 1600), Some((1600, 1200)));
        assert_eq!(super::fit_within(3000, 4000, 1024), Some((768, 1024)));
        assert_eq!(super::fit_within(800, 600, 1600), None);
        assert_eq!(super::fit_within(1600, 900, 1600), None);
        assert_eq!(super::fit_within(5000, 10, 640), Some((640, 1)));
    }
}

// file

/// get query count and sum
#[tauri::command]
pub async fn get_query_count_and_sum(params: QueryParams) -> Result<(i64, i64, Option<i64>, Option<i64>), String> {
    let mut trace = crate::t_protocol::ThumbnailTrace::new(0, "query_count_and_sum");
    let result = AFile::get_query_count_and_sum(&params)
        .map_err(|e| format!("Error while getting query files count: {}", e));
    trace.mark("done", 0);
    result
}

/// get query time line
#[tauri::command]
pub async fn get_query_time_line(params: QueryParams) -> Result<Vec<ATimeLine>, String> {
    AFile::get_query_time_line(&params)
        .map_err(|e| format!("Error while getting query timeline: {}", e))
}

/// get query file
#[tauri::command]
pub async fn get_query_files(
    params: QueryParams,
    offset: i64,
    limit: i64,
) -> Result<Vec<AFile>, String> {
    AFile::get_query_files(&params, offset, limit)
        .map_err(|e| format!("Error while getting query files: {}", e))
}

static CATEGORY_COUNT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Counts and filtered results share the CLI predicates without loading a model.
#[tauri::command]
pub async fn search_categories(query: String, filters: Vec<(String, String)>, file_type: Option<i64>, source: Option<String>) -> Result<serde_json::Value, String> {
    use std::sync::atomic::Ordering;
    let generation = source.is_none().then(|| CATEGORY_COUNT_GENERATION.fetch_add(1, Ordering::SeqCst) + 1);
    tauri::async_runtime::spawn_blocking(move || {
        let path = t_storage::get_current_db_path()?;
        let conn = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e|e.to_string())?;
        conn.execute_batch("PRAGMA mmap_size=2147483648").map_err(|e|e.to_string())?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut options = crate::t_search::SearchOptions::parse(&["--".into(), query])?;
        options.filters = filters;
        if let Some(mask) = file_type.filter(|mask| *mask > 0) { options.filters.push(("file_mask".into(), mask.to_string())); }
        if let Some(source) = source {
            options.filters.push(("match".into(), source));
            let index = crate::t_search::category_index(&tx, &options)?;
            let visible_ids = index.iter().map(|row| row.0).collect::<Vec<_>>();
            let files = AFile::get_files_by_ids_on(&tx, &visible_ids[..visible_ids.len().min(256)])?;
            return Ok(serde_json::json!({"text_matches": files, "text_index": index}));
        }
        let mut counts = serde_json::Map::new();
        for source in ["person", "tag", "scene", "object", "ocr"] {
            if generation.is_some_and(|generation| CATEGORY_COUNT_GENERATION.load(Ordering::SeqCst) != generation) { return Err("Search cancelled".into()); }
            let mut scoped = options.clone();
            scoped.filters.push((source.into(), scoped.query.clone()));
            scoped.query.clear();
            let count = crate::t_search::category_index(&tx, &scoped)?.len();
            counts.insert(source.into(), serde_json::json!(count));
        }
        Ok(serde_json::Value::Object(counts))
    }).await.map_err(|e|e.to_string())?
}

/// Shared ordinary-word search, including metadata and visual descriptions.
#[tauri::command]
pub async fn search_plain_photos(app_handle: AppHandle, query: String, filters: Option<Vec<(String, String)>>, file_type: Option<i64>, model: Option<i64>, phase: Option<String>, generation: Option<u64>, exclude_ids: Option<Vec<i64>>, initial_limit: Option<usize>) -> Result<serde_json::Value, String> {
    use std::sync::atomic::Ordering;
    let _ = model; // Keep accepting legacy callers; description search always uses English.
    let visual_only = phase.as_deref() == Some("visual");
    let text_only = phase.as_deref() == Some("text");
    let generation = if visual_only { generation.ok_or("Missing search generation")? }
        else { PLAIN_SEARCH_GENERATION.fetch_add(1, Ordering::SeqCst) + 1 };
    // SQLite scans and ONNX inference must never run on the async/UI executor.
    tauri::async_runtime::spawn_blocking(move || {
        let started = std::time::Instant::now();
        let cancelled = || PLAIN_SEARCH_GENERATION.load(Ordering::SeqCst) != generation;
        if cancelled() { return Err("Search cancelled".into()); }
        // Capture one library path and use its read snapshot for both ranking
        // and hydration. Inference must not hold the library-switch lock.
        let path = t_storage::get_current_db_path()?;
        let mut options = crate::t_search::SearchOptions::parse(&["--".into(), query])?;
        options.filters.extend(filters.unwrap_or_default());
        if let Some(mask) = file_type.filter(|mask| *mask > 0 && *mask & 7 != 0) {
            options.filters.push(("file_mask".into(), mask.to_string()));
        }
        let models = crate::t_models::app_dir(&app_handle, "search");
        let encode_ms = std::cell::Cell::new(0.0);
        let model_load_ms = std::cell::Cell::new(0.0);
        let mut encode = |query: &str| {
            let start = std::time::Instant::now();
            let result = crate::t_advanced_ai::encode_clip_text_query_cancellable(&models, query, &cancelled).map(|(vector,load_ms)| {
                model_load_ms.set(load_ms);
                vector
            });
            encode_ms.set(start.elapsed().as_secs_f64()*1000.0);
            result
        };
        // Cold model loading and inference happen before the matrix mutex and
        // read snapshot. Recheck name anchors inside the ranking snapshot.
        let prepared_query = if visual_only {
            let conn = rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e|e.to_string())?;
            crate::t_search::plain_visual_plan(&conn,&options)?.1
        } else { None };
        let mut prepared_vector = prepared_query.as_deref().map(&mut encode);
        if cancelled() { return Err("Search cancelled".into()); }
        let run = |tx: &rusqlite::Connection, cache: Option<&mut Option<crate::t_search::SearchRows>>| {
        let mut matches = if text_only {
            crate::t_search::PlainMatches { text_ids: crate::t_search::cached_plain_text_ids(&tx, &options)?, ..Default::default() }
        } else if visual_only {
            if crate::t_search::plain_visual_plan(tx,&options)?.1 != prepared_query { return Err("Search cancelled".into()); }
            crate::t_search::plain_visual_matches(&tx, &options, |_| prepared_vector.take().ok_or("Missing prepared text embedding")?, cache.ok_or("Missing visual cache")?, &exclude_ids.unwrap_or_default(), &cancelled)?
        } else { crate::t_search::plain_matches_with_encoder(&tx, &options, &mut encode)? };
        if cancelled() { return Err("Search cancelled".into()); }
        let inferred_ids = if text_only { crate::t_search::inferred_plain_text_ids(tx, &options, &matches.text_ids)? } else { vec![] };
        let match_reasons = if text_only { crate::t_search::text_match_reasons(tx, &options, &matches.text_ids)? } else { Default::default() };
        let metadata_ids = match_reasons.iter().filter_map(|(id,reasons)| crate::t_search::requires_camera_match(reasons).then_some(*id)).collect::<Vec<_>>();
        let inferred: std::collections::HashSet<_> = inferred_ids.iter().copied().collect();
        matches.text_ids.sort_by_key(|id| inferred.contains(id));
        let rank_ms = started.elapsed().as_secs_f64()*1000.0;
        let initial_limit = initial_limit.unwrap_or(usize::MAX).max(128);
        let text_index = if text_only && matches.text_ids.len() > initial_limit {
            Some(AFile::get_search_index_on(tx, &matches.text_ids)?)
        } else { None };
        let text_ids: Vec<_> = text_index.as_ref().map(|rows| rows.iter().filter(|row| row.6).take(initial_limit).map(|row| row.0).collect())
            .unwrap_or_else(|| matches.text_ids.clone());
        let ids: Vec<_> = text_ids.iter().copied().chain(matches.visual.iter().map(|(id,_)| *id)).collect();
        let mut files: HashMap<_,_> = AFile::get_files_by_ids_on(&tx, &ids)?.into_iter().filter_map(|file| file.id.map(|id| (id,file))).collect();
        let text: Vec<_> = text_ids.iter().filter_map(|id| files.remove(id)).collect();
        let visual: Vec<_> = matches.visual.iter().filter_map(|(id,_)| files.remove(id)).collect();
        Ok(serde_json::json!({"text_matches":text,"text_index":text_index,"inferred_ids":inferred_ids,"match_reasons":match_reasons,"metadata_ids":metadata_ids,"visual_matches":visual,"semantic_error":matches.semantic_error,
            "generation":generation,"encode_ms":encode_ms.get(),"rank_ms":rank_ms,
            "model_load_ms":model_load_ms.get(),"matrix_bytes":matches.matrix_bytes,
            "matrix_load_ms":matches.matrix_load_ms,"scan_ms":matches.scan_ms,
            "hydrate_ms":started.elapsed().as_secs_f64()*1000.0-rank_ms,
            "elapsed_ms":started.elapsed().as_secs_f64()*1000.0}))
        };
        if visual_only {
            crate::t_search::with_plain_search_snapshot(std::path::Path::new(&path), &cancelled, |tx,cache| run(tx,Some(cache)))
        } else {
            let conn = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
            conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
            conn.execute_batch("PRAGMA mmap_size=2147483648").map_err(|e| e.to_string())?;
            let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
            run(&tx,None)
        }
    }).await.map_err(|e| e.to_string())?
}

static PLAIN_SEARCH_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[tauri::command]
pub fn cancel_plain_search() {
    PLAIN_SEARCH_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// Get file metadata for a bounded set of IDs without traversing a virtualized query.
#[tauri::command]
pub async fn get_files_by_ids(file_ids: Vec<i64>) -> Result<Vec<AFile>, String> {
    AFile::get_files_by_ids(&file_ids)
        .map_err(|e| format!("Error while getting files by IDs: {}", e))
}

#[tauri::command]
pub async fn get_selection_summary(file_ids: Vec<i64>) -> Result<(i64, i64, Option<i64>, Option<i64>), String> {
    AFile::get_selection_summary(&file_ids)
}

/// Get grouped render rows for a normal query.
/// The result includes group header rows, file item rows, group metadata, and row counts for virtual scrolling.
#[tauri::command]
pub async fn get_grouped_query_rows(
    params: QueryParams,
    offset: i64,
    limit: i64,
) -> Result<GroupedQueryResult, String> {
    let mut trace = crate::t_protocol::ThumbnailTrace::new(offset, "query_grouped_rows");
    let result = AFile::get_grouped_query_rows(&params, offset, limit)
        .map_err(|e| format!("Error while getting grouped query rows: {}", e));
    trace.mark(match (params.people_all, params.folders_all) {
        (true, true) => "library",
        (true, false) => "people",
        (false, true) => "folders",
        _ => "other",
    }, limit.max(0) as usize);
    result
}

/// Picasa-style flat Folders list: every folder that directly holds visible pictures,
/// with count and picture date range, in the order of the continuous Folders view.
#[tauri::command]
pub async fn get_folder_sections(params: QueryParams) -> Result<Vec<FolderSection>, String> {
    let mut trace = crate::t_protocol::ThumbnailTrace::new(0, "query_sidebar_folder_sections");
    let result = AFile::get_folder_sections(&params)
        .map_err(|e| format!("Error while getting folder sections: {}", e));
    trace.mark("done", 0);
    result
}

/// Get all file ids in one group for a normal query.
/// Used by the group header checkbox so selecting a group is not limited to loaded rows.
#[tauri::command]
pub async fn get_group_file_ids(params: QueryParams, group_id: String) -> Result<Vec<i64>, String> {
    AFile::get_group_file_ids(&params, &group_id)
        .map_err(|e| format!("Error while getting group file ids: {}", e))
}

/// Get a file's index in the flattened grouped query result.
#[tauri::command]
pub async fn get_grouped_file_position(
    params: QueryParams,
    file_id: i64,
) -> Result<Option<i64>, String> {
    AFile::get_grouped_file_position(&params, file_id)
        .map_err(|e| format!("Error while getting grouped file position: {}", e))
}

/// Get all file ids in the current normal query.
/// Used by Select All to support large virtualized result sets without loading every file object.
#[tauri::command]
pub async fn get_query_file_ids(params: QueryParams) -> Result<Vec<i64>, String> {
    AFile::get_query_file_ids(&params)
        .map_err(|e| format!("Error while getting query file ids: {}", e))
}

#[tauri::command]
pub async fn get_library_visible_counts() -> Result<t_sqlite::LibraryVisibleCounts, String> {
    AFile::get_library_visible_counts()
        .map_err(|e| format!("Error while getting library visible counts: {}", e))
}

#[tauri::command]
pub async fn get_query_file_position(
    params: QueryParams,
    file_id: i64,
) -> Result<Option<i64>, String> {
    AFile::get_query_file_position(&params, file_id)
        .map_err(|e| format!("Error while getting query file position: {}", e))
}

// collection

#[tauri::command]
pub async fn list_collections() -> Result<Vec<ACollection>, String> {
    run_command(move || {
        ACollection::list().map_err(|e| format!("Error while listing collections: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_collection_counts() -> Result<HashMap<i64, i64>, String> {
    run_command(move || {
        ACollection::get_counts()
            .map_err(|e| format!("Error while getting collection counts: {}", e))
    }).await
}

#[tauri::command]
pub fn create_collection(name: &str) -> Result<ACollection, String> {
    ACollection::create(name).map_err(|e| format!("Error while creating collection: {}", e))
}

#[tauri::command]
pub fn rename_collection(id: i64, name: &str) -> Result<usize, String> {
    ACollection::rename(id, name).map_err(|e| format!("Error while renaming collection: {}", e))
}

#[tauri::command]
pub fn delete_collection(id: i64) -> Result<usize, String> {
    ACollection::delete(id).map_err(|e| format!("Error while deleting collection: {}", e))
}

#[tauri::command]
pub fn reorder_collections(items: Vec<ACollectionOrder>) -> Result<usize, String> {
    ACollection::reorder(items).map_err(|e| format!("Error while reordering collections: {}", e))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionAddResult {
    pub added: usize,
    pub skipped: usize,
    pub added_file_ids: Vec<i64>,
    pub skipped_file_ids: Vec<i64>,
}

#[tauri::command]
pub fn add_files_to_collection(
    collection_id: i64,
    file_ids: Vec<i64>,
) -> Result<CollectionAddResult, String> {
    ACollection::add_files(collection_id, file_ids)
        .map(|(added_file_ids, skipped_file_ids)| CollectionAddResult {
            added: added_file_ids.len(),
            skipped: skipped_file_ids.len(),
            added_file_ids,
            skipped_file_ids,
        })
        .map_err(|e| format!("Error while adding files to collection: {}", e))
}

#[tauri::command]
pub fn remove_files_from_collection(
    collection_id: i64,
    file_ids: Vec<i64>,
) -> Result<usize, String> {
    ACollection::remove_files(collection_id, file_ids)
        .map_err(|e| format!("Error while removing files from collection: {}", e))
}

#[tauri::command]
pub async fn get_collection_selection_counts(
    file_ids: Vec<i64>,
) -> Result<Vec<ACollectionSelectionCount>, String> {
    run_command(move || {
        ACollection::get_selection_counts(&file_ids)
            .map_err(|e| format!("Error while getting collection selection counts: {}", e))
    }).await
}

#[tauri::command]
pub fn clear_collection(collection_id: i64) -> Result<usize, String> {
    ACollection::clear(collection_id).map_err(|e| format!("Error while clearing collection: {}", e))
}

#[tauri::command]
pub async fn get_collection_file_ids(collection_id: i64) -> Result<Vec<i64>, String> {
    run_command(move || {
        ACollection::file_ids(collection_id)
            .map_err(|e| format!("Error while getting collection file ids: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_file_collections(file_id: i64) -> Result<Vec<AFileCollection>, String> {
    run_command(move || {
        ACollection::for_file(file_id)
            .map_err(|e| format!("Error while getting file collections: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_collection_count_and_sum(
    collection_id: i64,
    params: QueryParams,
) -> Result<(i64, i64, Option<i64>, Option<i64>), String> {
    run_command(move || {
        AFile::get_collection_count_and_sum(collection_id, &params)
            .map_err(|e| format!("Error while getting collection count: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_collection_files(
    collection_id: i64,
    params: QueryParams,
    offset: i64,
    limit: i64,
) -> Result<Vec<AFile>, String> {
    run_command(move || {
        AFile::get_collection_files(collection_id, &params, offset, limit)
            .map_err(|e| format!("Error while getting collection files: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_collection_grouped_query_rows(
    collection_id: i64,
    params: QueryParams,
    offset: i64,
    limit: i64,
) -> Result<GroupedQueryResult, String> {
    run_command(move || {
        AFile::get_collection_grouped_query_rows(collection_id, &params, offset, limit)
            .map_err(|e| format!("Error while getting grouped collection rows: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_collection_group_file_ids(
    collection_id: i64,
    params: QueryParams,
    group_id: String,
) -> Result<Vec<i64>, String> {
    run_command(move || {
        AFile::get_collection_group_file_ids(collection_id, &params, &group_id)
            .map_err(|e| format!("Error while getting collection group file ids: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_collection_query_file_ids(
    collection_id: i64,
    params: QueryParams,
) -> Result<Vec<i64>, String> {
    run_command(move || {
        AFile::get_collection_query_file_ids(collection_id, &params)
            .map_err(|e| format!("Error while getting collection query file ids: {}", e))
    }).await
}

#[tauri::command]
pub async fn get_smart_query_count_and_sum(params: SmartQueryParams) -> Result<(i64, i64, Option<i64>, Option<i64>), String> {
    AFile::get_smart_query_count_and_sum(&params)
        .map_err(|e| format!("Error while getting smart query files count: {}", e))
}

#[tauri::command]
pub async fn get_smart_query_time_line(params: SmartQueryParams) -> Result<Vec<ATimeLine>, String> {
    AFile::get_smart_query_time_line(&params)
        .map_err(|e| format!("Error while getting smart query timeline: {}", e))
}

#[tauri::command]
pub async fn get_smart_query_files(
    params: SmartQueryParams,
    offset: i64,
    limit: i64,
) -> Result<Vec<AFile>, String> {
    AFile::get_smart_query_files(&params, offset, limit)
        .map_err(|e| format!("Error while getting smart query files: {}", e))
}

/// Get grouped render rows for a smart query.
/// The result includes group header rows, file item rows, group metadata, and row counts for virtual scrolling.
#[tauri::command]
pub async fn get_smart_grouped_query_rows(
    params: SmartQueryParams,
    offset: i64,
    limit: i64,
) -> Result<GroupedQueryResult, String> {
    AFile::get_smart_grouped_query_rows(&params, offset, limit)
        .map_err(|e| format!("Error while getting smart grouped query rows: {}", e))
}

/// Get all file ids in one group for a smart query.
/// Used by the group header checkbox so selecting a group is not limited to loaded rows.
#[tauri::command]
pub async fn get_smart_group_file_ids(
    params: SmartQueryParams,
    group_id: String,
) -> Result<Vec<i64>, String> {
    AFile::get_smart_group_file_ids(&params, &group_id)
        .map_err(|e| format!("Error while getting smart group file ids: {}", e))
}

/// Get all file ids in the current smart query.
/// Used by Select All to support large virtualized result sets without loading every file object.
#[tauri::command]
pub async fn get_smart_query_file_ids(params: SmartQueryParams) -> Result<Vec<i64>, String> {
    AFile::get_smart_query_file_ids(&params)
        .map_err(|e| format!("Error while getting smart query file ids: {}", e))
}

#[tauri::command]
pub async fn get_smart_query_file_position(
    params: SmartQueryParams,
    file_id: i64,
) -> Result<Option<i64>, String> {
    AFile::get_smart_query_file_position(&params, file_id)
        .map_err(|e| format!("Error while getting smart query file position: {}", e))
}

/// get all files from the folder
#[tauri::command]
pub async fn get_folder_files(
    file_type: i64,
    sort_type: i64,
    sort_order: i64,
    folder_id: i64,
    folder_path: String,
    from_db_only: Option<bool>,
) -> Result<(Vec<AFile>, u32, u32), String> {
    run_command(move || {
        let folder_path = folder_path.as_str();
        Ok(t_utils::get_folder_files(
            file_type,
            sort_type,
            sort_order,
            folder_id,
            folder_path,
            from_db_only.unwrap_or(false) || !t_advanced_ai::background_enabled(),
        ))
    }).await
}

/// sync a single folder's mtime and DB records with the filesystem
#[tauri::command]
pub async fn sync_album_folder_mtimes(
    app_handle: tauri::AppHandle,
    album_id: i64,
    folder_id: i64,
    folder_path: String,
    group_raw_jpeg_pairs: bool,
) -> Result<crate::t_utils::FolderMtimeSyncResult, String> {
    if !t_advanced_ai::background_enabled() {
        return Ok(crate::t_utils::FolderMtimeSyncResult::default());
    }
    let sync_app_handle = app_handle.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        if !t_advanced_ai::background_enabled() {
            return Ok(crate::t_utils::FolderMtimeSyncResult::default());
        }
        crate::t_utils::sync_single_folder(
            &sync_app_handle,
            album_id,
            folder_id,
            &folder_path,
            group_raw_jpeg_pairs,
        )
    })
    .await
    .map_err(|e| format!("folder sync task failed: {}", e))??;
    if !result.folder_path_migrations.is_empty() {
        let _ = app_handle.emit(
            "album-folder-paths-migrated",
            &result.folder_path_migrations,
        );
    }
    Ok(result)
}

/// Refresh the subfolder tree below a folder without scanning its files.
#[tauri::command]
pub async fn refresh_album_subfolders(
    app_handle: tauri::AppHandle,
    album_id: i64,
    folder_path: String,
) -> Result<(), String> {
    let migrations = tauri::async_runtime::spawn_blocking(move || {
        t_utils::refresh_album_subfolders(album_id, &folder_path)
    })
    .await
    .map_err(|error| format!("Subfolder refresh task failed: {error}"))??;
    if !migrations.is_empty() {
        let _ = app_handle.emit("album-folder-paths-migrated", &migrations);
    }
    Ok(())
}

#[tauri::command]
pub async fn is_directory_accessible(path: String) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        let path = path.as_str();
        t_utils::directory_accessible(path)
    }).await.unwrap_or(false)
}

/// True when the folder (including subfolders) holds no files at all, so the grid can say
/// "This folder is empty" instead of "No files found". Stops at the first file it meets.
#[tauri::command]
pub async fn is_directory_empty(path: String) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        if !t_utils::directory_accessible(&path) {
            return false;
        }
        !walkdir::WalkDir::new(&path)
            .into_iter()
            .filter_map(Result::ok)
            .any(|entry| entry.file_type().is_file())
    })
    .await
    .unwrap_or(false)
}

/// get the thumbnail count of the folder
#[tauri::command]
pub async fn get_folder_thumb_count(file_type: i64, folder_id: i64) -> i64 {
    AThumb::get_folder_thumb_count(file_type, folder_id).unwrap_or_default()
}

/// edit an image
#[tauri::command]
pub async fn edit_image(params: t_image::EditParams, confirm_overwrite: Option<bool>) -> Result<bool, String> {
    if t_image::export_requires_confirmation(&params) && !confirm_overwrite.unwrap_or(false) {
        return Err("Overwriting an existing file requires explicit confirmation".into());
    }
    Ok(t_image::edit_image(params).await)
}

/// Calculate maximum auto-inscribed crop rectangle for straighten rotation using closed-form trigonometric formula
#[tauri::command]
pub fn calculate_inscribed_crop(
    width: f64,
    height: f64,
    angle_deg: f64,
    aspect_ratio: Option<f64>,
) -> Result<crate::lap_render::geometry::InscribedCrop, String> {
    if width <= 0.0 || height <= 0.0 {
        return Err("Invalid image dimensions".into());
    }
    Ok(crate::lap_render::geometry::calculate_inscribed_crop_with_aspect(
        width,
        height,
        angle_deg,
        aspect_ratio,
    ))
}

/// copy an edited image to clipboard
#[tauri::command]
pub async fn save_image_recipe(file_id: i64, params: t_image::EditParams) -> Result<String, String> {
    run_command(move || {
        crate::t_edit_recipe::save(file_id, params)
    }).await
}

#[tauri::command]
pub fn restore_image_recipe(file_id: i64, reset: bool, redo: Option<bool>) -> Result<String, String> {
    if redo.unwrap_or(false) {crate::t_edit_recipe::redo(file_id)} else {crate::t_edit_recipe::restore(file_id, reset)}
}

#[tauri::command]
pub async fn get_rendered_faces(file_id:i64)->Result<Vec<t_sqlite::Face>,String> {
    crate::t_edit_recipe::rendered_faces(file_id)
}

/// copy an edited image to clipboard
#[tauri::command]
pub async fn copy_edited_image(params: t_image::EditParams) -> Result<bool, String> {
    Ok(t_image::copy_edited_image_to_clipboard(params).await)
}

/// Copy up to 10 content items to the clipboard (a paired item has two files).
#[tauri::command]
pub async fn copy_images(
    app_handle: tauri::AppHandle,
    file_paths: Vec<String>,
) -> Result<usize, String> {
    t_image::copy_files_to_clipboard(&app_handle, file_paths).await
}

/// rename a file
#[tauri::command]
pub async fn rename_file(file_id: i64, file_path: String, new_name: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let file_path = file_path.as_str();
        let new_name = new_name.as_str();
        let sidecar_rename_plan = build_apple_sidecar_rename_plan(file_id, file_path, new_name).ok()?;
        if !preflight_rename_plan(file_path, new_name, &sidecar_rename_plan) {
            return None;
        }
        let original_db_names = collect_original_rename_db_names(file_id, &sidecar_rename_plan);

        let mut renamed_sidecars: Vec<(PathBuf, PathBuf)> = Vec::new();
        for plan in &sidecar_rename_plan {
            if let Err(error) = fs::rename(&plan.old_path, &plan.new_path) {
                eprintln!(
                    "Failed to rename sidecar '{}' to '{}': {}",
                    plan.old_path.display(),
                    plan.new_path.display(),
                    error
                );
                rollback_renamed_sidecars(renamed_sidecars);
                return None;
            }
            renamed_sidecars.push((plan.old_path.clone(), plan.new_path.clone()));
        }

        match t_utils::rename_file(file_path, new_name) {
            Some(new_file_path) => {
                let mut db_updates = vec![(
                    file_id,
                    new_name.to_string(),
                    Some(t_utils::natural_sort_key(&new_name.to_lowercase())),
                )];
                for plan in &sidecar_rename_plan {
                    if let Some(sidecar_file_id) = plan.file_id {
                        db_updates.push((
                            sidecar_file_id,
                            plan.new_name.clone(),
                            Some(t_utils::natural_sort_key(&plan.new_name.to_lowercase())),
                        ));
                    }
                }
                if let Err(e) = AFile::batch_update_names(&db_updates) {
                    eprintln!("Error while renaming file group in DB: {}", e);
                    rollback_rename_changes(
                        file_path,
                        Some(&new_file_path),
                        renamed_sidecars,
                        &original_db_names,
                    );
                    return None;
                }
                Some(new_file_path)
            }
            None => {
                rollback_renamed_sidecars(renamed_sidecars);
                None
            }
        }
    }).await.ok().flatten()
}

/// move a file to dest folder
#[tauri::command]
pub async fn move_file(
    file_id: i64,
    file_path: String,
    new_folder_id: i64,
    new_folder_path: String,
    conflict_policy: String,
) -> Result<String, String> {
    run_command(move || move_file_blocking(file_id, &file_path, new_folder_id, &new_folder_path, &conflict_policy)).await
}

fn move_file_blocking(
    file_id: i64,
    file_path: &str,
    new_folder_id: i64,
    new_folder_path: &str,
    conflict_policy: &str,
) -> Result<String, String> {
    let old_file_info = AFile::get_file_info(file_id).ok().flatten();
    let old_album_id = old_file_info.as_ref().and_then(|file| file.album_id);
    let new_album_id = AFolder::get_by_id(new_folder_id)
        .ok()
        .flatten()
        .map(|folder| folder.album_id);
    let policy = t_utils::FileConflictPolicy::from_str(conflict_policy);
    let (primary_target, sidecar_plans) =
        resolve_group_primary_target(Some(file_id), file_path, new_folder_path, policy)?;
    let mut replaced_file_ids = Vec::new();
    let mut source_file_ids = HashSet::from([file_id]);
    for plan in &sidecar_plans {
        if let Some(component_id) = plan.file_id {
            source_file_ids.insert(component_id);
        }
    }
    if policy == t_utils::FileConflictPolicy::Replace {
        collect_replaced_file_ids_for_targets(
            new_folder_id,
            std::iter::once(&primary_target).chain(sidecar_plans.iter().map(|plan| &plan.new_path)),
            &source_file_ids,
            &mut replaced_file_ids,
        );
    }

    let mut component_transfers = Vec::new();
    for plan in &sidecar_plans {
        let source_path = plan.old_path.to_string_lossy().into_owned();
        match t_utils::move_file_to_path_with_policy(&source_path, &plan.new_path, policy) {
            Ok(transfer) => {
                component_transfers.push((plan.file_id, plan.old_path.clone(), transfer))
            }
            Err(error) => {
                for (_, original_path, transfer) in component_transfers {
                    let _ = transfer.rollback_move(&original_path);
                }
                return Err(error);
            }
        }
    }

    let transfer = match t_utils::move_file_to_path_with_policy(file_path, &primary_target, policy)
    {
        Ok(transfer) => transfer,
        Err(error) => {
            for (_, original_path, transfer) in component_transfers {
                let _ = transfer.rollback_move(&original_path);
            }
            return Err(error);
        }
    };

    let component_file_ids = component_transfers
        .iter()
        .filter_map(|(component_id, _, _)| *component_id)
        .collect::<Vec<_>>();
    if let Err(error) = AFile::update_moved_file_group(
        file_id,
        &component_file_ids,
        &replaced_file_ids,
        new_folder_id,
    ) {
        let rollback_error = transfer.rollback_move(Path::new(file_path)).err();
        for (_, original_path, transfer) in component_transfers {
            let _ = transfer.rollback_move(&original_path);
        }
        return Err(match rollback_error {
            Some(rollback_error) => format!(
                "Error while moving file group in DB: {}; rollback also failed: {}",
                error, rollback_error
            ),
            None => format!("Error while moving file group in DB: {}", error),
        });
    }

    if let (Some(old_album_id), Some(new_album_id)) = (old_album_id, new_album_id) {
        let _ = AThumb::relocate_for_file(file_id, old_album_id, new_album_id)
            .map_err(|e| format!("Error while relocating thumbnail cache: {}", e));
    }
    for (component_id, _, transfer) in component_transfers {
        if let Some(component_id) = component_id {
            if let (Some(old_album_id), Some(new_album_id)) = (old_album_id, new_album_id) {
                let _ = AThumb::relocate_for_file(component_id, old_album_id, new_album_id)
                    .map_err(|e| {
                        format!("Error while relocating Live Photo thumbnail cache: {}", e)
                    });
            }
        }
        transfer.finalize()?;
    }
    transfer.finalize()
}

/// move a file outside the library and remove its database record
#[tauri::command]
pub async fn move_file_outside_library(
    file_id: i64,
    file_path: String,
    new_folder_path: String,
    conflict_policy: String,
) -> Result<String, String> {
    run_command(move || move_file_outside_library_blocking(file_id, &file_path, &new_folder_path, &conflict_policy)).await
}

fn move_file_outside_library_blocking(
    file_id: i64,
    file_path: &str,
    new_folder_path: &str,
    conflict_policy: &str,
) -> Result<String, String> {
    let policy = t_utils::FileConflictPolicy::from_str(conflict_policy);
    let (primary_target, sidecar_plans) =
        resolve_group_primary_target(Some(file_id), file_path, new_folder_path, policy)?;
    let mut component_transfers = Vec::new();
    for plan in &sidecar_plans {
        let source_path = plan.old_path.to_string_lossy().into_owned();
        match t_utils::move_file_to_path_with_policy(&source_path, &plan.new_path, policy) {
            Ok(transfer) => {
                component_transfers.push((plan.file_id, plan.old_path.clone(), transfer))
            }
            Err(error) => {
                for (_, original_path, transfer) in component_transfers {
                    let _ = transfer.rollback_move(&original_path);
                }
                return Err(error);
            }
        }
    }

    let transfer = match t_utils::move_file_to_path_with_policy(file_path, &primary_target, policy)
    {
        Ok(transfer) => transfer,
        Err(error) => {
            for (_, original_path, transfer) in component_transfers {
                let _ = transfer.rollback_move(&original_path);
            }
            return Err(error);
        }
    };

    let mut delete_ids = vec![file_id];
    for (component_id, _, _) in &component_transfers {
        if let Some(component_id) = component_id {
            delete_ids.push(*component_id);
        }
    }

    if let Err(error) = AFile::batch_delete(&delete_ids) {
        let rollback_error = transfer.rollback_move(Path::new(file_path)).err();
        for (_, original_path, transfer) in component_transfers {
            let _ = transfer.rollback_move(&original_path);
        }
        return Err(match rollback_error {
            Some(rollback_error) => format!(
                "Error while removing file from DB: {}; rollback also failed: {}",
                error, rollback_error
            ),
            None => format!("Error while removing file from DB: {}", error),
        });
    }

    for (_, _, transfer) in component_transfers {
        transfer.finalize()?;
    }
    transfer.finalize()
}

/// copy a file to dest folder
#[tauri::command]
pub async fn copy_file(
    file_path: String,
    new_folder_path: String,
    conflict_policy: String,
) -> Result<String, String> {
    run_command(move || copy_file_blocking(&file_path, &new_folder_path, &conflict_policy)).await
}

fn copy_file_blocking(
    file_path: &str,
    new_folder_path: &str,
    conflict_policy: &str,
) -> Result<String, String> {
    let policy = t_utils::FileConflictPolicy::from_str(conflict_policy);
    let (primary_target, sidecar_plans) =
        resolve_group_primary_target(None, file_path, new_folder_path, policy)?;
    let mut sidecar_transfers = Vec::new();
    for plan in &sidecar_plans {
        let source_path = plan.old_path.to_string_lossy().into_owned();
        match t_utils::copy_file_to_path_with_policy(&source_path, &plan.new_path, policy) {
            Ok(transfer) => sidecar_transfers.push(transfer),
            Err(error) => {
                rollback_copied_transfers(sidecar_transfers);
                return Err(error);
            }
        }
    }

    let transfer = match t_utils::copy_file_to_path_with_policy(file_path, &primary_target, policy)
    {
        Ok(transfer) => transfer,
        Err(error) => {
            rollback_copied_transfers(sidecar_transfers);
            return Err(error);
        }
    };

    let copied_file_path = match transfer.finalize() {
        Ok(path) => path,
        Err(error) => {
            rollback_copied_transfers(sidecar_transfers);
            return Err(error);
        }
    };
    for transfer in sidecar_transfers {
        transfer.finalize()?;
    }
    Ok(copied_file_path)
}

fn register_imported_file(folder_id: i64, path: String) -> Result<Option<AFile>, String> {
    let result = t_utils::get_file_type(&path)
        .ok_or_else(|| format!("Unsupported file type: {path}"))
        .and_then(|kind| AFile::add_to_db(folder_id, &path, kind, chrono::Utc::now().timestamp_millis()));
    match result {
        Ok((file, _)) => Ok(Some(file)),
        Err(error) => match std::fs::remove_file(&path) {
            Ok(()) => Err(error),
            Err(cleanup) => Err(format!("{error}; removing {path} failed: {cleanup}")),
        },
    }
}

/// import a file into a folder preserving the original file name
#[tauri::command]
pub async fn import_file(
    file_path: String,
    folder_id: i64,
    folder_path: String,
) -> Result<Option<AFile>, String> {
    run_command(move || {
        let file_path = file_path.as_str();
        let folder_path = folder_path.as_str();
        // Validate the source is a supported type *before* copying.
        t_utils::get_file_type(file_path)
            .ok_or_else(|| format!("Unsupported file type: {}", file_path))?;

        let new_path = t_utils::import_file(file_path, folder_path)
            .ok_or_else(|| format!("Failed to copy file: {}", file_path))?;
        register_imported_file(folder_id, new_path)
    }).await
}

/// Import media from a folder and organize it below the album root by date.
#[tauri::command]
pub async fn import_and_organize(
    app_handle: AppHandle,
    state: State<'_, ImportCancellation>,
    album_id: i64,
    source_path: String,
    destination_path: String,
    layout: String,
    completed_paths: Vec<String>,
) -> Result<(), String> {
    {
        let mut import = state.0.lock().map_err(|_| "Import cancellation state is unavailable")?;
        if import.running {
            return Err("An import is already in progress".to_string());
        }
        import.cancelled = false;
        import.running = true;
    }
    let cancellation = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = t_utils::import_and_organize(
            album_id,
            &source_path,
            &destination_path,
            &layout,
            completed_paths.into_iter().collect(),
            |progress| { let _ = app_handle.emit("import-organize-progress", progress); },
            || cancellation.lock().map(|import| import.cancelled).unwrap_or(true),
        );
        if let Ok(mut import) = cancellation.lock() {
            import.running = false;
        }
        let payload = match result {
            Ok(result) => ImportOrganizeFinished { result: Some(result), error: None },
            Err(error) => ImportOrganizeFinished { result: None, error: Some(error) },
        };
        let _ = app_handle.emit("import-organize-finished", payload);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_import_and_organize(state: State<ImportCancellation>) -> Result<(), String> {
    state.0.lock().map_err(|_| "Import cancellation state is unavailable")?.cancelled = true;
    Ok(())
}

/// import an image from a URL into a folder preserving the original file name when possible
#[tauri::command]
pub async fn import_url(
    url: &str,
    folder_id: i64,
    folder_path: String,
) -> Result<Option<AFile>, String> {
    import_url_inner(url, folder_id, folder_path).await
}

/// Import an image from the macOS drag pasteboard (for browser-sourced drags
/// where Tauri cannot provide file paths).
#[tauri::command]
pub async fn import_from_drag(
    folder_id: i64,
    folder_path: String,
) -> Result<Option<AFile>, String> {
    let url = crate::t_pasteboard::get_drag_image_url()
        .ok_or_else(|| "No image URL found in drag pasteboard".to_string())?;
    import_url_inner(&url, folder_id, folder_path).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragPayload {
    pub file_paths: Vec<String>,
    pub url: Option<String>,
}

#[tauri::command]
pub fn get_drag_payload() -> DragPayload {
    DragPayload {
        file_paths: crate::t_pasteboard::get_drag_file_paths(),
        url: crate::t_pasteboard::get_drag_image_url(),
    }
}

async fn import_url_inner(
    url: &str,
    folder_id: i64,
    folder_path: String,
) -> Result<Option<AFile>, String> {
    let url = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
    if url.scheme() != "https" { return Err("Image imports require HTTPS".into()); }
    let client = reqwest::Client::builder().https_only(true)
        .connect_timeout(std::time::Duration::from_secs(10))
        .read_timeout(std::time::Duration::from_secs(30))
        .timeout(std::time::Duration::from_secs(300))
        .build().map_err(|e| e.to_string())?;
    let mut response = client.get(url.clone()).send()
        .await
        .map_err(|e| format!("Failed to download image: {}", e))?;

    // Reject HTTP error statuses
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "Server returned {} {}",
            status.as_u16(),
            status.canonical_reason().unwrap_or("")
        ));
    }

    // Require a supported image content type — validate via the shared
    // MIME→extension table so the response form the importer can name.
    let mime = {
        let ct = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| "Response missing Content-Type header".to_string())?;
        let m = ct.split(';').next().unwrap_or(ct).trim().to_string();
        t_utils::image_mime_to_ext(&m).ok_or_else(|| format!("Unsupported image format: {}", m))?;
        m
    };
    let original_name = response
        .headers()
        .get("content-disposition")
        .and_then(|value| value.to_str().ok())
        .and_then(filename_from_content_disposition)
        .or_else(|| filename_from_url(response.url().as_str()))
        .or_else(|| filename_from_url(url.as_str()));

    const LIMIT: u64 = 512 * 1024 * 1024;
    if response.content_length().is_some_and(|len| len > LIMIT) {
        return Err("Image exceeds the 512 MiB download limit".into());
    }
    let ext = t_utils::image_mime_to_ext(&mime).ok_or("Unsupported image format")?;
    let name = original_name.as_deref().and_then(|n| t_utils::download_filename(n, ext))
        .unwrap_or_else(|| format!("IMG_{}.{}", chrono::Local::now().format("%Y%m%d_%H%M%S"), ext));
    let destination = std::path::Path::new(&folder_path).join(name);
    let temp = tempfile::Builder::new().prefix(".lap-download-").tempfile_in(folder_path).map_err(|e| e.to_string())?;
    let mut writer = tokio::fs::File::from_std(temp.reopen().map_err(|e| e.to_string())?);
    let mut total = 0_u64;
    let mut header = Vec::with_capacity(12);
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        total = checked_download_length(total, chunk.len(), LIMIT)?;
        header.extend_from_slice(&chunk[..chunk.len().min(12 - header.len())]);
        tokio::io::AsyncWriteExt::write_all(&mut writer, &chunk).await.map_err(|e| e.to_string())?;
    }
    tokio::io::AsyncWriteExt::flush(&mut writer).await.map_err(|e| e.to_string())?;
    drop(writer);
    if !t_utils::validate_image_bytes(ext, &header) { return Err("Image content does not match its media type".into()); }
    tauri::async_runtime::spawn_blocking(move || {
        let new_path = t_utils::publish_download(temp, destination)?.to_string_lossy().into_owned();
        register_imported_file(folder_id, new_path)
    })
    .await
    .map_err(|e| format!("Failed to save file: {}", e))?
}

fn checked_download_length(total: u64, chunk: usize, limit: u64) -> Result<u64, String> {
    total.checked_add(chunk as u64).filter(|n| *n <= limit)
        .ok_or_else(|| "Image exceeds the 512 MiB download limit".into())
}

#[tokio::test]
async fn download_limit_counts_all_chunks_rejects_http_before_network_io() {
    let error = import_url_inner("http://localhost/image.jpg", 0, String::new()).await.err().unwrap();
    assert!(error.contains("HTTPS"));
}

#[test]
fn download_limit_counts_all_chunks() {
    assert_eq!(checked_download_length(7, 3, 10).unwrap(), 10);
    assert!(checked_download_length(7, 4, 10).is_err());
    assert!(checked_download_length(u64::MAX, 1, u64::MAX).is_err());
}

fn filename_from_content_disposition(value: &str) -> Option<String> {
    for part in value.split(';') {
        if let Some((key, raw_value)) = part.trim().split_once('=') {
            if key.trim().eq_ignore_ascii_case("filename*") {
                let raw_value = raw_value.trim().trim_matches('"');
                let encoded = raw_value
                    .split_once("''")
                    .map_or(raw_value, |(_, value)| value);
                return clean_import_filename(&percent_decode_utf8(encoded));
            }
        }
    }

    for part in value.split(';') {
        if let Some((key, raw_value)) = part.trim().split_once('=') {
            if key.trim().eq_ignore_ascii_case("filename") {
                return clean_import_filename(raw_value.trim().trim_matches('"'));
            }
        }
    }

    None
}

fn filename_from_url(url: &str) -> Option<String> {
    let without_query = url.split('?').next().unwrap_or(url);
    let without_fragment = without_query.split('#').next().unwrap_or(without_query);
    let last_segment = without_fragment.trim_end_matches('/').rsplit('/').next()?;
    clean_import_filename(&percent_decode_utf8(last_segment))
}

fn clean_import_filename(name: &str) -> Option<String> {
    let normalized = name.replace('\\', "/");
    let filename = Path::new(&normalized)
        .file_name()
        .and_then(|item| item.to_str())?
        .trim();
    if filename.is_empty() || filename.contains('\0') {
        None
    } else {
        Some(filename.to_string())
    }
}

fn percent_decode_utf8(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = char::from(bytes[index + 1]).to_digit(16);
            let low = char::from(bytes[index + 2]).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push(((high << 4) | low) as u8);
                index += 3;
                continue;
            }
        }

        decoded.push(bytes[index]);
        index += 1;
    }

    String::from_utf8(decoded).unwrap_or_else(|_| value.to_string())
}

#[test]
fn percent_decode_utf8_handles_mixed_and_malformed_escapes() {
    for (input, expected) in [
        ("%E2%82%AC%20é", "€ é"), ("%中", "%中"), ("%aé", "%aé"),
        ("%4G%41%", "%4GA%"), ("%FF%20", "%FF%20"), ("a+b", "a+b"),
    ] {
        assert_eq!(percent_decode_utf8(input), expected);
    }
}

/// Import a file from raw bytes (used by DOM-based drag-drop on Windows
/// where Tauri native file paths are unavailable).
#[tauri::command]
pub async fn import_file_bytes(
    bytes: Vec<u8>,
    name: String,
    folder_id: i64,
    folder_path: String,
) -> Result<Option<AFile>, String> {
    if bytes.is_empty() {
        return Err("Dropped file is empty".to_string());
    }
    let dest_folder = folder_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let new_path = t_utils::save_bytes_with_name(&bytes, &name, &dest_folder)
            .ok_or_else(|| "Failed to save dropped file".to_string())?;
        register_imported_file(folder_id, new_path)
    })
    .await
    .map_err(|e| format!("Failed to save file: {}", e))?
}

fn import_clipboard_file(
    file_path: &Path,
    folder_id: i64,
    folder_path: &str,
) -> Result<AFile, String> {
    let source = file_path
        .to_str()
        .ok_or_else(|| format!("Invalid clipboard file path: {}", file_path.display()))?;
    t_utils::get_file_type(source)
        .ok_or_else(|| format!("Unsupported file type: {}", file_path.display()))?;
    let new_path = t_utils::import_file(source, folder_path)
        .ok_or_else(|| format!("Failed to copy file: {}", file_path.display()))?;
    let file_type = t_utils::get_file_type(&new_path).ok_or_else(|| {
        let _ = std::fs::remove_file(&new_path);
        format!("Unsupported file type after copy: {}", new_path)
    })?;
    let now = chrono::Utc::now().timestamp_millis();
    match AFile::add_to_db(folder_id, &new_path, file_type, now) {
        Ok((file, _)) => Ok(file),
        Err(error) => {
            let _ = std::fs::remove_file(&new_path);
            Err(error)
        }
    }
}

#[tauri::command]
pub async fn has_importable_clipboard(_app_handle: tauri::AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(clipboard_data) = crate::t_pasteboard::get_clipboard_import_data(&_app_handle).await
        else {
            return false;
        };

        if clipboard_data.file_paths.iter().any(|path| {
            std::path::Path::new(path).is_file() && t_utils::get_file_type(path).is_some()
        }) {
            return true;
        }

        if clipboard_data.png.is_some() {
            return true;
        }
    }

    let Ok(mut clipboard) = arboard::Clipboard::new() else {
        return false;
    };

    if let Ok(file_paths) = clipboard.get().file_list() {
        if file_paths
            .iter()
            .any(|path| path.is_file() && path.to_str().and_then(t_utils::get_file_type).is_some())
        {
            return true;
        }
    }

    clipboard.get_image().is_ok()
}

/// Import copied image files while preserving their original format and
/// metadata. Fall back to a PNG only when the clipboard contains pixels
/// without a backing file, such as a screenshot.
#[tauri::command]
pub async fn import_clipboard(
    _app_handle: tauri::AppHandle,
    folder_id: i64,
    folder_path: &str,
) -> Result<Vec<AFile>, String> {
    #[cfg(target_os = "linux")]
    {
        let clipboard_data = crate::t_pasteboard::get_clipboard_import_data(&_app_handle).await?;
        if !clipboard_data.file_paths.is_empty() {
            let mut imported = Vec::new();
            for path in clipboard_data
                .file_paths
                .iter()
                .map(std::path::Path::new)
                .filter(|path| path.is_file())
            {
                let supported = path.to_str().and_then(t_utils::get_file_type).is_some();
                if !supported {
                    continue;
                }
                match import_clipboard_file(path, folder_id, folder_path) {
                    Ok(file) => imported.push(file),
                    Err(error) => eprintln!(
                        "Failed to import clipboard file {}: {}",
                        path.display(),
                        error
                    ),
                }
            }
            if !imported.is_empty() {
                return Ok(imported);
            }
        }

        if let Some(png) = clipboard_data.png {
            let new_path = t_utils::save_bytes_to_folder(&png, "image/png", folder_path)
                .ok_or_else(|| "Failed to save clipboard image".to_string())?;
            let file_type = t_utils::get_file_type(&new_path).ok_or_else(|| {
                let _ = std::fs::remove_file(&new_path);
                format!("Unsupported file type: {}", new_path)
            })?;
            let now = chrono::Utc::now().timestamp_millis();
            return match AFile::add_to_db(folder_id, &new_path, file_type, now) {
                Ok((file, _)) => Ok(vec![file]),
                Err(error) => {
                    let _ = std::fs::remove_file(&new_path);
                    Err(error)
                }
            };
        }

        if !clipboard_data.file_paths.is_empty() {
            return Err("Clipboard does not contain supported image files".to_string());
        }
    }

    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Failed to open clipboard: {}", e))?;
    if let Ok(file_paths) = clipboard.get().file_list() {
        if !file_paths.is_empty() {
            let mut imported = Vec::new();
            for path in file_paths.iter().filter(|path| path.is_file()) {
                let supported = path.to_str().and_then(t_utils::get_file_type).is_some();
                if !supported {
                    continue;
                }
                match import_clipboard_file(path, folder_id, folder_path) {
                    Ok(file) => imported.push(file),
                    Err(error) => eprintln!(
                        "Failed to import clipboard file {}: {}",
                        path.display(),
                        error
                    ),
                }
            }
            if !imported.is_empty() {
                return Ok(imported);
            }
            return Err("Clipboard does not contain supported image files".to_string());
        }
    }

    let clipboard_image = clipboard
        .get_image()
        .map_err(|e| format!("No image found in clipboard: {}", e))?;
    let width = u32::try_from(clipboard_image.width)
        .map_err(|_| "Clipboard image width is too large".to_string())?;
    let height = u32::try_from(clipboard_image.height)
        .map_err(|_| "Clipboard image height is too large".to_string())?;
    let rgba = image::RgbaImage::from_raw(width, height, clipboard_image.bytes.into_owned())
        .ok_or_else(|| "Clipboard image data is invalid".to_string())?;

    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode clipboard image: {}", e))?;
    let new_path = t_utils::save_bytes_to_folder(bytes.get_ref(), "image/png", folder_path)
        .ok_or_else(|| "Failed to save clipboard image".to_string())?;
    let file_type = t_utils::get_file_type(&new_path).ok_or_else(|| {
        let _ = std::fs::remove_file(&new_path);
        format!("Unsupported file type: {}", new_path)
    })?;
    let now = chrono::Utc::now().timestamp_millis();
    match AFile::add_to_db(folder_id, &new_path, file_type, now) {
        Ok((file, _)) => Ok(vec![file]),
        Err(error) => {
            let _ = std::fs::remove_file(&new_path);
            Err(error)
        }
    }
}

/// delete a file
#[tauri::command]
pub async fn delete_file(file_id: i64, file_path: String) -> Result<BatchDeleteResult, String> {
    run_command(move || {
        let file_path = file_path.as_str();
        delete_file_group(file_id, file_path, false)
    }).await
}

/// delete a file permanently
#[tauri::command]
pub async fn delete_file_permanently(
    file_id: i64,
    file_path: String,
) -> Result<BatchDeleteResult, String> {
    run_command(move || {
        let file_path = file_path.as_str();
        delete_file_group(file_id, file_path, true)
    }).await
}

fn verified_file_path(id: i64, supplied: &str) -> Result<String, String> {
    let path = AFile::get_file_info(id)?.and_then(|file| file.file_path)
        .ok_or_else(|| format!("No catalogue path for file {id}"))?;
    if std::path::Path::new(&path) != std::path::Path::new(supplied) {
        return Err(format!("Catalogue path changed for file {id}"));
    }
    Ok(path)
}

fn delete_file_group(
    file_id: i64,
    file_path: &str,
    permanently: bool,
) -> Result<BatchDeleteResult, String> {
    let stored_path = verified_file_path(file_id, file_path)?;
    let file_path = stored_path.as_str();
    let component_files = AFile::live_photo_component_files(file_id)?;
    let mut deleted_file_ids = Vec::with_capacity(component_files.len() + 1);
    let mut delete_errors = Vec::new();

    let primary_result = if permanently {
        t_utils::delete_file_permanently(file_path)
    } else {
        t_utils::trash_path(file_path)
    };
    if let Err(error) = primary_result {
        if permanently {
            return Err(error);
        }
        return Ok(BatchDeleteResult {
            failed_count: 1,
            deleted_file_ids: Vec::new(),
            trash_failed_file_ids: vec![file_id],
        });
    }
    deleted_file_ids.push(file_id);

    for component in &component_files {
        if let Some(path) = component.file_path.as_deref() {
            let result = if permanently {
                t_utils::delete_file_permanently(path)
            } else {
                t_utils::trash_path(path)
            };
            match result {
                Ok(_) => {
                    if let Some(id) = component.id {
                        deleted_file_ids.push(id);
                    }
                }
                Err(error) => delete_errors.push(format!(
                    "Failed to delete Live Photo sidecar '{}': {}",
                    path, error
                )),
            }
        }
    }

    if let Err(error) = delete_apple_aae_sidecars(file_path, permanently) {
        delete_errors.push(format!("Failed to delete Apple sidecar: {}", error));
    }

    AFile::batch_delete(&deleted_file_ids)
        .map_err(|e| format!("Error while deleting removed files from DB: {}", e))?;

    let failed_count = usize::from(!delete_errors.is_empty());
    for error in delete_errors {
        eprintln!("{}", error);
    }
    Ok(BatchDeleteResult {
        failed_count,
        deleted_file_ids,
        trash_failed_file_ids: Vec::new(),
    })
}

/// delete a file from db
#[tauri::command]
pub fn delete_db_file(file_id: i64) -> Result<usize, String> {
    // delete the file from db
    AFile::delete(file_id).map_err(|e| format!("Error while deleting file from DB: {}", e))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDeleteFile {
    pub file_id: i64,
    pub file_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDeleteResult {
    pub deleted_file_ids: Vec<i64>,
    pub failed_count: usize,
    pub trash_failed_file_ids: Vec<i64>,
}

#[tauri::command]
pub async fn batch_delete_files(
    files: Vec<BatchDeleteFile>,
    permanently: bool,
) -> Result<BatchDeleteResult, String> {
    tauri::async_runtime::spawn_blocking(move || delete_files_grouped(files, permanently))
        .await
        .map_err(|e| format!("Failed to run batch delete: {}", e))?
}

/// Delete files together with their Live Photo and Apple sidecar components.
/// Kept synchronous so other backend workflows can share the same semantics.
pub(crate) fn delete_files_grouped(
    files: Vec<BatchDeleteFile>,
    permanently: bool,
) -> Result<BatchDeleteResult, String> {
    struct DeleteGroup {
        primary_id: i64,
        primary_path: String,
        components: Vec<(i64, String)>,
        aae_sidecars: Vec<String>,
    }

    let mut delete_groups = Vec::with_capacity(files.len());
    let mut seen_ids = HashSet::new();
    let mut seen_aae_paths = HashSet::new();
    for file in &files {
        let primary_path = verified_file_path(file.file_id, &file.file_path)?;
        if !seen_ids.insert(file.file_id) {
            continue;
        }
        let mut component_targets = Vec::new();
        if let Ok(components) = AFile::live_photo_component_files(file.file_id) {
            for component in components {
                if let (Some(id), Some(path)) = (component.id, component.file_path) {
                    if seen_ids.insert(id) {
                        component_targets.push((id, path));
                    }
                }
            }
        }
        let mut aae_sidecars = Vec::new();
        for sidecar in apple_aae_sidecar_paths(&primary_path) {
            let sidecar_path = sidecar.to_string_lossy().into_owned();
            if seen_aae_paths.insert(sidecar_path.to_ascii_lowercase()) {
                aae_sidecars.push(sidecar_path);
            }
        }
        delete_groups.push(DeleteGroup {
            primary_id: file.file_id,
            primary_path,
            components: component_targets,
            aae_sidecars,
        });
    }

    let mut deleted_file_ids = Vec::new();
    let mut failed_count = 0usize;
    let mut trash_failed_file_ids = Vec::new();
    for group in &delete_groups {
        let result = if permanently {
            t_utils::delete_file_permanently(&group.primary_path)
        } else {
            t_utils::trash_path(&group.primary_path)
        };
        if result.is_err() {
            failed_count += 1;
            if !permanently {
                trash_failed_file_ids.push(group.primary_id);
            }
            continue;
        }
        deleted_file_ids.push(group.primary_id);
        let mut group_failed = false;

        for (file_id, file_path) in &group.components {
            let result = if permanently {
                t_utils::delete_file_permanently(file_path)
            } else {
                t_utils::trash_path(file_path)
            };
            if result.is_ok() {
                deleted_file_ids.push(*file_id);
            } else {
                group_failed = true;
                eprintln!("Failed to delete Live Photo sidecar: {}", file_path);
            }
        }

        for sidecar_path in &group.aae_sidecars {
            let result = if permanently {
                t_utils::delete_file_permanently(sidecar_path)
            } else {
                t_utils::trash_path(sidecar_path)
            };
            if result.is_err() {
                group_failed = true;
                eprintln!("Failed to delete Apple sidecar: {}", sidecar_path);
            }
        }

        if group_failed {
            failed_count += 1;
        }
    }

    AFile::batch_delete(&deleted_file_ids)
        .map_err(|e| format!("Error while deleting files from DB: {}", e))?;
    Ok(BatchDeleteResult {
        failed_count,
        deleted_file_ids,
        trash_failed_file_ids,
    })
}

/// edit a file's comment
#[tauri::command]
pub async fn edit_file_comment(file_id: i64, comment: String) -> Result<usize, String> {
    run_command(move || {
        let comment = comment.as_str();
        let res = AFile::update_column(file_id, "comments", &comment)
            .map_err(|e| format!("Error while editing file comment: {}", e))?;
        let _ = crate::t_xmp::sync_file_xmp(file_id);
        Ok(res)
    }).await
}

/// Remove unreferenced thumbnail cache files. When `library_id` is provided,
/// cleans that library's cache; otherwise falls back to the current library.
/// Runs on a blocking thread because it walks the cache directory and issues
/// many small `remove_file` calls — heavy IO must not block the main thread
/// (see project convention: async + spawn_blocking for heavy IO commands).
#[tauri::command]
pub async fn clean_unused_thumbnail_cache(library_id: Option<String>) -> Result<t_sqlite::ThumbnailCacheCleanupResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        AThumb::clean_unused_cache(library_id.as_deref())
    })
    .await
    .map_err(|e| format!("Failed to join clean thumbnail cache task: {}", e))?
}

/// get a file's thumb image, if not exist, create a new one
#[tauri::command]
pub async fn get_file_thumb(
    app_handle: tauri::AppHandle,
    file_id: i64,
    file_path: &str,
    file_type: i64,
    orientation: i32,
    thumbnail_size: u32,
    raw_thumbnail_source: String,
    force_regenerate: bool,
    thumbnail_seek_percent: Option<u8>,
) -> Result<Option<AThumb>, String> {
    if let Some(thumb) = AThumb::get_thumb_if_available(
        file_id,
        file_path,
        thumbnail_size,
        orientation,
        raw_thumbnail_source == "embedded",
        force_regenerate,
    )
    .map_err(|e| format!("Error while getting thumbnail: {}", e))?
    {
        return Ok(Some(thumb));
    }

    let album_id = AFile::get_file_info(file_id)
        .map_err(|e| format!("Error while getting file info for thumbnail: {}", e))?
        .and_then(|file| file.album_id)
        .unwrap_or(0);

    AThumb::schedule_background_generation_for_library(
        app_handle,
        file_id,
        file_path.to_string(),
        file_type,
        orientation,
        thumbnail_size,
        raw_thumbnail_source == "embedded",
        album_id,
        force_regenerate,
        thumbnail_seek_percent,
    );

    Ok(None)
}

/// get a file's thumb image by id, if not exist, create a new one in background
#[tauri::command]
pub async fn get_file_thumb_by_id(
    app_handle: tauri::AppHandle,
    file_id: i64,
    thumbnail_size: u32,
    raw_thumbnail_source: String,
    force_regenerate: bool,
) -> Result<Option<AThumb>, String> {
    let Some(file) = AFile::get_file_info(file_id)
        .map_err(|e| format!("Error while getting file info for thumbnail: {}", e))?
    else {
        return Ok(None);
    };

    let Some(file_path) = file.file_path.clone() else {
        return Ok(None);
    };

    let file_type = file.file_type.unwrap_or(0);
    let orientation = file.e_orientation.unwrap_or(1) as i32;

    if let Some(thumb) = AThumb::get_thumb_if_available(
        file_id,
        &file_path,
        thumbnail_size,
        orientation,
        raw_thumbnail_source == "embedded",
        force_regenerate,
    )
    .map_err(|e| format!("Error while getting thumbnail: {}", e))?
    {
        return Ok(Some(thumb));
    }

    AThumb::schedule_background_generation_for_library(
        app_handle,
        file_id,
        file_path,
        file_type,
        orientation,
        thumbnail_size,
        raw_thumbnail_source == "embedded",
        file.album_id.unwrap_or(0),
        force_regenerate,
        None,
    );

    Ok(None)
}

/// get multiple thumbnails in one IPC call; missing thumbnails are generated in background
#[tauri::command]
pub async fn get_file_thumbs(
    app_handle: tauri::AppHandle,
    files: Vec<ThumbRequest>,
    thumbnail_size: u32,
    raw_thumbnail_source: String,
    force_regenerate: bool,
    trust_cached: bool,
) -> Result<Vec<Option<AThumb>>, String> {
    crate::t_protocol::thumbnail_work(move || {
        let mut thumbs = Vec::with_capacity(files.len());
        let file_ids: Vec<i64> = files
            .iter()
            .map(|request| request.file_id)
            .filter(|file_id| *file_id > 0)
            .collect();
        let mut fetched_thumbs = if force_regenerate {
            HashMap::new()
        } else {
            AThumb::fetch_many(&file_ids)
                .map_err(|e| format!("Error while fetching thumbnails: {}", e))?
        };

        for request in files {
            if request.file_id <= 0 {
                thumbs.push(None);
                continue;
            }

            let mut file_path = request.file_path;
            let mut file_type = request.file_type.unwrap_or(0);
            let mut orientation = request.orientation.unwrap_or(1);
            let mut album_id = request.album_id.unwrap_or(0);

            if file_path.is_none()
                || request.file_type.is_none()
                || request.orientation.is_none()
                || album_id <= 0
            {
                if let Some(file) = AFile::get_file_info(request.file_id)
                    .map_err(|e| format!("Error while getting file info for thumbnail: {}", e))?
                {
                    if file_path.is_none() {
                        file_path = file.file_path;
                    }
                    if request.file_type.is_none() {
                        file_type = file.file_type.unwrap_or(0);
                    }
                    if request.orientation.is_none() {
                        orientation = file.e_orientation.unwrap_or(1) as i32;
                    }
                    if album_id <= 0 {
                        album_id = file.album_id.unwrap_or(0);
                    }
                }
            }

            let Some(file_path) = file_path else {
                thumbs.push(None);
                continue;
            };

            if let Some(fetched_thumb) = fetched_thumbs.remove(&request.file_id) {
                if let Some(thumb) = AThumb::resolve_fetched_thumb_if_available(
                    fetched_thumb,
                    &file_path,
                    thumbnail_size,
                    orientation,
                    raw_thumbnail_source == "embedded",
                    force_regenerate,
                    trust_cached,
                )
                .map_err(|e| format!("Error while getting thumbnail: {}", e))?
                {
                    thumbs.push(Some(thumb));
                    continue;
                }
            }

            AThumb::schedule_background_generation_for_library(
                app_handle.clone(),
                request.file_id,
                file_path,
                file_type,
                orientation,
                thumbnail_size,
                raw_thumbnail_source == "embedded",
                album_id,
                force_regenerate,
                None,
            );

            thumbs.push(None);
        }

        Ok(thumbs)
    }).await?
}

/// get a file's info
#[tauri::command]
pub async fn get_file_info(file_id: i64) -> Result<Option<AFile>, String> {
    AFile::get_file_info(file_id).map_err(|e| format!("Error while getting file info: {}", e))
}

/// Extract the embedded MP4 from an Android Motion Photo into the cache and
/// return its path so the frontend can play it through the normal video
/// pipeline (`prepare_video`). Cached by file size + mtime so an edited file
/// invalidates its extracted copy.
#[tauri::command]
pub async fn prepare_motion_photo_video(file_id: i64) -> Result<String, String> {
    run_command(move || {
        let file = AFile::get_file_info(file_id)
            .map_err(|e| format!("Error while looking up file: {}", e))?
            .ok_or_else(|| "File not found in catalog".to_string())?;
        let file_path = file
            .file_path
            .as_deref()
            .filter(|p| !p.is_empty())
            .ok_or_else(|| "File has no cataloged path".to_string())?;
        let stored_offset = file
            .motion_photo_offset
            .filter(|o| *o > 0)
            .ok_or_else(|| "File is not a Motion Photo".to_string())?;

        let metadata = fs::metadata(file_path).map_err(|e| format!("Failed to stat file: {}", e))?;
        let mtime_secs = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let library_id = t_config::load_app_config()?.current_library_id;
        let cache_dir = t_config::get_app_cache_dir()?
            .join(library_id)
            .join("motion");
        fs::create_dir_all(&cache_dir).map_err(|e| format!("Failed to create cache dir: {}", e))?;

        let version_prefix = format!("{}-{}-{}-", file_id, metadata.len(), mtime_secs);
        // Fast path: if the stored offset's cache entry already exists, return it
        // without re-detecting (which would read the whole file).
        let stored_cache = cache_dir.join(format!("{}{}.mp4", version_prefix, stored_offset));
        if stored_cache.exists() {
            return Ok(stored_cache.to_string_lossy().into_owned());
        }

        // Cache miss: re-evaluate at playback time so files indexed before an
        // improved detector use the authoritative XMP offset without a rescan.
        let offset = crate::t_motion_photo::detect_motion_photo(Path::new(file_path))
            .map(|offset| offset as i64)
            .unwrap_or(stored_offset);
        let offset_u64 = offset as u64;
        // Validate the offset still points at an MP4 box. An edited/replaced file is
        // no longer a motion photo, and extracting from a stale offset would produce
        // a bogus video.
        if offset_u64 >= metadata.len()
            || !crate::t_motion_photo::is_mp4_at_offset(Path::new(file_path), offset_u64)
        {
            return Err("File is not a Motion Photo".to_string());
        }
        if offset != stored_offset {
            AFile::update_column(file_id, "motion_photo_offset", &offset)
                .map_err(|e| format!("Failed to update Motion Photo offset: {}", e))?;
        }

        let cache_path = cache_dir.join(format!("{}{}.mp4", version_prefix, offset));
        if cache_path.exists() {
            return Ok(cache_path.to_string_lossy().into_owned());
        }
        extract_embedded_mp4(file_path, offset_u64, &cache_path)?;
        evict_stale_motion_videos(&cache_dir, file_id, &cache_path);
        Ok(cache_path.to_string_lossy().into_owned())
    }).await
}

/// Drop cache entries superseded by `keep` (an updated offset or an earlier
/// version of the same file) so the cache does not grow unbounded.
fn evict_stale_motion_videos(cache_dir: &Path, file_id: i64, keep: &Path) {
    let file_prefix = format!("{}-", file_id);
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let stale = path != keep
            && path.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                // Never touch in-progress `.part` temp files of concurrent
                // extractions.
                n.starts_with(&file_prefix) && n.ends_with(".mp4")
            });
        if stale {
            let _ = fs::remove_file(path);
        }
    }
}

fn extract_embedded_mp4(source: &str, offset: u64, dest: &Path) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut src = fs::File::open(source).map_err(|e| format!("Failed to open source: {}", e))?;
    src.seek(SeekFrom::Start(offset))
        .map_err(|e| format!("Failed to seek to video offset: {}", e))?;
    let temp_path = dest.with_extension(format!("mp4-{}.part", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut dst = fs::File::create(&temp_path)
            .map_err(|e| format!("Failed to create cache file: {}", e))?;
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            let n = src.read(&mut buf).map_err(|e| format!("Failed to read source: {}", e))?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n])
                .map_err(|e| format!("Failed to write cache file: {}", e))?;
        }
        dst.sync_all()
            .map_err(|e| format!("Failed to finalize cache file: {}", e))?;
        match fs::rename(&temp_path, dest) {
            Ok(()) => Ok(()),
            // Another request may have completed the same cache entry first.
            Err(_) if dest.exists() => {
                let _ = fs::remove_file(&temp_path);
                Ok(())
            }
            Err(e) => Err(format!("Failed to publish cache file: {}", e)),
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

/// update a file's info
#[tauri::command]
pub async fn update_file_info(file_id: i64, file_path: String) -> Result<Option<AFile>, String> {
    run_command(move || {
        let file_path = file_path.as_str();
        let now = chrono::Utc::now().timestamp_millis();
        AFile::update_file_info(file_id, file_path, now)
            .map_err(|e| format!("Error while updating file info: {}", e))
    }).await
}

/// Force a selected file refresh without accepting a stale frontend file path.
#[tauri::command]
pub async fn refresh_selected_file_info(library_id: String, file_id: i64) -> Result<Option<AFile>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = FILE_REFRESH_LIBRARY_LOCK.lock().map_err(|e| e.to_string())?;
        if t_config::load_app_config()?.current_library_id != library_id {
            return Err("Library changed".to_string());
        }
        let old = AFile::get_file_info(file_id)?.ok_or("File not found")?;
        let path = old.file_path.as_deref().ok_or("File path missing")?;
        let updated = AFile::update_file_info(file_id, path, chrono::Utc::now().timestamp_millis())?;
        if let Some(ref file) = updated {
            let content_changed = old.modified_at != file.modified_at || old.size != file.size;
            if content_changed || old.width != file.width || old.height != file.height
                || old.e_orientation != file.e_orientation {
                AThumb::delete(file_id)?;
            }
            if content_changed {
                AFile::update_column(file_id, "embeds", &Option::<Vec<u8>>::None)?;
            }
        }
        AFile::get_file_info(file_id)
    }).await.map_err(|e| format!("File refresh task failed: {e}"))?
}

/// The Timeline ribbon's months for the view's query (LAP-091), oldest first.
#[tauri::command]
pub async fn get_date_histogram(params: QueryParams) -> Result<Vec<crate::t_sqlite::ADateHistogramBucket>, String> {
    tauri::async_runtime::spawn_blocking(move || AFile::get_date_histogram(&params))
        .await.map_err(|e| format!("Timeline task failed: {e}"))?
}

/// Whether a photo's saved edits leave it different from its original: a recipe or auto-enhance.
fn has_saved_edits(edits: Option<&str>) -> bool {
    let doc = crate::t_edit_recipe::state(edits);
    doc["recipe"].is_object() || doc["auto_enhance"].as_bool().unwrap_or(false)
}

/// Revert to Original (LAP-RE-03): true when the photo has an original to go back to - its
/// `.picasaoriginals/<filename>` copy on disk, or (with `file_id`) saved edits in the library.
#[tauri::command]
pub fn has_picasa_original(file_path: String, file_id: Option<i64>) -> Result<bool, String> {
    if crate::t_image::has_picasaoriginals_backup(Path::new(&file_path))? { return Ok(true); }
    Ok(match file_id {
        Some(id) => AFile::get_file_info(id)?.is_some_and(|f| has_saved_edits(f.edits.as_deref())),
        None => false,
    })
}

/// Revert to Original: the photo's bytes come back from `.picasaoriginals/<filename>` when that copy
/// exists (the file's info is re-read and its thumbnail and embedded preview dropped, as Refresh
/// file info does), and its saved edits are reset as Undo All Edits does (still undoable).
/// Returns whether anything changed.
#[tauri::command]
pub async fn revert_to_picasa_original(file_path: String, file_id: Option<i64>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let restored = crate::t_image::restore_from_picasaoriginals(Path::new(&file_path))?;
        let mut changed = restored;
        if let Some(id) = file_id {
            if let Some(file) = AFile::get_file_info(id)? {
                if has_saved_edits(file.edits.as_deref()) {
                    crate::t_edit_recipe::restore(id, true)?;
                    changed = true;
                }
                if restored {
                    AFile::update_file_info(id, &file_path, chrono::Utc::now().timestamp_millis())?;
                    AThumb::delete(id)?;
                    AFile::update_column(id, "embeds", &Option::<Vec<u8>>::None)?;
                }
            }
        }
        Ok(changed)
    }).await.map_err(|e| format!("Revert task failed: {e}"))?
}

/// add or refresh a file in db and return the indexed file info
#[tauri::command]
pub fn add_file_to_db(folder_id: i64, file_path: &str) -> Result<Option<AFile>, String> {
    let file_type = t_utils::get_file_type(file_path)
        .ok_or_else(|| format!("Unsupported file type: {}", file_path))?;
    let now = chrono::Utc::now().timestamp_millis();
    let (file, _) = AFile::add_to_db(folder_id, file_path, file_type, now)?;
    Ok(Some(file))
}

/// check if file exists
#[tauri::command]
pub fn check_file_exists(file_path: &str) -> bool {
    Path::new(file_path).exists()
}

/// set a file's rotate status
#[tauri::command]
pub fn set_file_rotate(file_id: i64, rotate: i32) -> Result<usize, String> {
    AFile::update_column(file_id, "rotate", &rotate)
        .map_err(|e| format!("Error while setting file rotate: {}", e))
}

/// get a file's has_tags status (true or false)
#[tauri::command]
pub async fn get_file_has_tags(file_id: i64) -> Result<bool, String> {
    AFile::get_has_tags(file_id)
        .map_err(|e| format!("Error while getting file has_tags status: {}", e))
}

// favorite

/// get all favorite folders
#[tauri::command]
pub async fn get_favorite_folders() -> Result<Vec<AFolder>, String> {
    AFolder::get_favorite_folders()
        .map_err(|e| format!("Error while getting favorite folders: {}", e))
}

/// get a folder's favorite status (true or false)
#[tauri::command]
pub async fn get_folder_favorite(folder_path: &str) -> Result<bool, String> {
    let is_favorite_opt = AFolder::get_is_favorite(folder_path)
        .map_err(|e| format!("Error while getting folder favorite: {}", e))?;

    match is_favorite_opt {
        Some(val) => Ok(val),
        None => Ok(false), // Default to false if not found
    }
}

/// set a folder's favorite status (true or false)
#[tauri::command]
pub fn set_folder_favorite(folder_id: i64, is_favorite: bool) -> Result<usize, String> {
    AFolder::update_column(folder_id, "is_favorite", &is_favorite)
        .map_err(|e| format!("Error while setting folder favorite: {}", e))
}

/// get a folder's search exclusion status (true or false)
#[tauri::command]
pub async fn get_folder_search_excluded(folder_path: &str) -> Result<bool, String> {
    let is_excluded_opt = AFolder::get_is_excluded_from_search(folder_path)
        .map_err(|e| format!("Error while getting folder search exclusion: {}", e))?;

    match is_excluded_opt {
        Some(is_excluded) => Ok(is_excluded),
        None => Ok(false),
    }
}

/// set a folder's search exclusion status (true or false)
#[tauri::command]
pub fn set_folder_search_excluded(
    album_id: i64,
    folder_path: &str,
    is_excluded: bool,
) -> Result<usize, String> {
    let folder = AFolder::add_to_db(album_id, folder_path)
        .map_err(|e| format!("Error while ensuring folder in DB: {}", e))?;
    let folder_id = folder
        .id
        .ok_or_else(|| "Folder was saved without an id".to_string())?;
    AFolder::update_column(folder_id, "is_excluded_from_search", &is_excluded)
        .map_err(|e| format!("Error while setting folder search exclusion: {}", e))
}

/// get a folder's face detection exclusion status (true or false)
#[tauri::command]
pub async fn get_folder_faces_excluded(folder_path: &str) -> Result<bool, String> {
    let is_excluded_opt = AFolder::get_faces_excluded(folder_path)
        .map_err(|e| format!("Error while getting folder face exclusion: {}", e))?;

    match is_excluded_opt {
        Some(is_excluded) => Ok(is_excluded),
        None => Ok(false),
    }
}

/// set a folder's face detection exclusion status (true or false)
#[tauri::command]
pub fn set_folder_faces_excluded(
    album_id: i64,
    folder_path: &str,
    is_excluded: bool,
) -> Result<usize, String> {
    let folder = AFolder::add_to_db(album_id, folder_path)
        .map_err(|e| format!("Error while ensuring folder in DB: {}", e))?;
    let folder_id = folder
        .id
        .ok_or_else(|| "Folder was saved without an id".to_string())?;
    AFolder::update_column(folder_id, "faces_excluded", &is_excluded)
        .map_err(|e| format!("Error while setting folder face exclusion: {}", e))
}

/// get a folder's AI detection exclusion status (true or false)
#[tauri::command]
pub async fn get_folder_ai_excluded(folder_path: &str) -> Result<bool, String> {
    let is_excluded_opt = AFolder::get_ai_excluded(folder_path)
        .map_err(|e| format!("Error while getting folder AI exclusion: {}", e))?;

    match is_excluded_opt {
        Some(is_excluded) => Ok(is_excluded),
        None => Ok(false),
    }
}

/// set a folder's AI detection exclusion status (true or false)
#[tauri::command]
pub fn set_folder_ai_excluded(
    album_id: i64,
    folder_path: &str,
    is_excluded: bool,
) -> Result<usize, String> {
    let folder = AFolder::add_to_db(album_id, folder_path)
        .map_err(|e| format!("Error while ensuring folder in DB: {}", e))?;
    let folder_id = folder
        .id
        .ok_or_else(|| "Folder was saved without an id".to_string())?;
    AFolder::update_column(folder_id, "ai_excluded", &is_excluded)
        .map_err(|e| format!("Error while setting folder AI exclusion: {}", e))
}

/// set a file's favorite status (true or false)
#[tauri::command]
pub fn set_file_favorite(file_id: i64, is_favorite: bool) -> Result<usize, String> {
    AFile::update_column(file_id, "is_favorite", &is_favorite)
        .map_err(|e| format!("Error while setting file favorite: {}", e))
}

#[tauri::command]
pub fn set_file_hidden(file_id: i64, is_hidden: bool) -> Result<usize, String> {
    AFile::set_hidden(file_id, is_hidden)
        .map_err(|e| format!("Error while setting file hidden: {}", e))
}

#[tauri::command]
pub fn set_show_hidden_pictures(show: bool) {
    crate::t_sqlite::set_show_hidden_pictures(show);
}

/// set a file's rating (0-5)
#[tauri::command]
pub fn set_file_rating(file_id: i64, rating: i32) -> Result<usize, String> {
    let clamped = rating.clamp(0, 5);
    let res = AFile::update_column(file_id, "rating", &clamped)
        .map_err(|e| format!("Error while setting file rating: {}", e))?;
    let _ = crate::t_xmp::sync_file_xmp(file_id);
    Ok(res)
}

/// Set a file's culling status (0: unreviewed, 1: pick, 2: reject).
#[tauri::command]
pub fn set_file_culling_flag(file_id: i64, culling_flag: i32) -> Result<usize, String> {
    let clamped = culling_flag.clamp(0, 2);
    AFile::update_column(file_id, "culling_flag", &clamped)
        .map_err(|e| format!("Error while setting file culling flag: {}", e))
}

/// Toggle 'I'm Feeling Lucky' 1-Click Auto Enhance non-destructive edit.
#[tauri::command]
pub fn toggle_auto_enhance(file_id: i64, enable: bool) -> Result<String, String> {
    crate::t_edit_recipe::enhance(file_id, enable)
}

/// Set I'm Feeling Lucky to one style (1-5) or back to Original (0) as one undoable step.
#[tauri::command]
pub fn set_lucky_style(file_id: i64, style: u8) -> Result<String, String> {
    crate::t_edit_recipe::lucky_style(file_id, style)
}

#[tauri::command]
pub fn copy_all_effects(file_id: i64) -> Result<serde_json::Value, String> {
    crate::t_edit_recipe::copy_effects(file_id)
}

#[tauri::command]
pub async fn paste_all_effects(file_ids: Vec<i64>, effects: serde_json::Value) -> Result<serde_json::Value, String> {
    run_command(move || {
        crate::t_edit_recipe::paste_effects(&file_ids, &effects)
    }).await
}

#[tauri::command]
pub async fn batch_edit_images(file_ids: Vec<i64>, op: String) -> Result<serde_json::Value, String> {
    run_command(move || {
        crate::t_edit_recipe::batch_edit(&file_ids, &op)
    }).await
}

/// Store a painted or gradient effect mask (a PNG data URL, white = full effect) for the photo
/// under its `.lapcasa-ai` folder, at the photo's size; returns the id an effect step names it by.
#[tauri::command]
pub async fn save_effect_mask(file_id: i64, png: String, feather: f32, inverted: bool, info: serde_json::Value) -> Result<String, String> {
    use base64::Engine;
    let file = crate::t_sqlite::AFile::get_file_info(file_id)?.ok_or("Photo not found")?;
    let path = file.file_path.filter(|p| !p.is_empty()).ok_or("Photo has no path")?;
    let data = base64::engine::general_purpose::STANDARD
        .decode(png.split_once(',').map_or(png.as_str(), |(_, b)| b))
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let size = crate::t_image::get_image_dimensions(&path).unwrap_or((0, 0));
        crate::t_edit_mask::save(Path::new(&path), &data, size, feather, inverted, info)
    }).await.map_err(|e| e.to_string())?
}

/// Content selection for effect masks (LAP-103). The model files live with the other models.
pub(crate) fn select_models_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    let dir = crate::t_models::app_dir(app, "selection");
    if dir.join(crate::t_edit_select::ENCODER_FILE).exists() { dir }
    else { crate::t_models::resolve("selection", &t_advanced_ai::default_models_dir()) }
}

/// Whether Subject / Sky / People / Click to select can work here, and why not if they cannot.
#[tauri::command]
pub async fn select_status(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let dir = select_models_dir(&app);
    tauri::async_runtime::spawn_blocking(move || crate::t_edit_select::status(&dir)).await.map_err(|e| e.to_string())
}

/// Encode the photo's preview for selection (once per photo; called when mask mode opens so the
/// first click is quick). Returns the preview size the selection points refer to.
#[tauri::command]
pub async fn select_prepare(app: tauri::AppHandle, file_id: i64) -> Result<serde_json::Value, String> {
    let dir = select_models_dir(&app);
    let file = crate::t_sqlite::AFile::get_file_info(file_id)?.ok_or("Photo not found")?;
    let path = file.file_path.clone().filter(|p| !p.is_empty()).ok_or("Photo has no path")?;
    let preview = t_image::get_or_create_preview_image(file_id, &path, file.e_orientation.unwrap_or(1) as i32).await?;
    tauri::async_runtime::spawn_blocking(move || crate::t_edit_select::prepare(&dir, file_id, &preview)).await.map_err(|e| e.to_string())?
}

/// Click to select: a soft mask (PNG data URL) for the clicked points, 0..1 of the preview.
#[tauri::command]
pub async fn select_points(app: tauri::AppHandle, file_id: i64, points: Vec<crate::t_edit_select::Point>) -> Result<crate::t_edit_select::Selection, String> {
    let dir = select_models_dir(&app);
    tauri::async_runtime::spawn_blocking(move || crate::t_edit_select::select_points(&dir, file_id, points)).await.map_err(|e| e.to_string())?
}

/// The library's face boxes for a photo, as fractions of its oriented frame.
fn face_boxes_as_fractions(file_id: i64, raw: (u32, u32), orientation: i32) -> Vec<[f32; 4]> {
    let Ok(conn) = crate::t_sqlite::open_conn() else { return Vec::new() };
    let Ok(mut stmt) = conn.prepare("SELECT bbox FROM faces WHERE file_id = ?1 AND bbox IS NOT NULL AND id NOT IN (SELECT face_id FROM face_ignores)") else { return Vec::new() };
    let rows: Vec<String> = stmt.query_map([file_id], |r| r.get::<_, String>(0)).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default();
    rows.iter().filter_map(|text| {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let b = [v["x"].as_f64()?, v["y"].as_f64()?, v["width"].as_f64()?, v["height"].as_f64()?];
        let (m, dims) = crate::t_edit_recipe::map_bbox(b, raw.0, raw.1, orientation, false, None)?;
        if dims[0] == 0 || dims[1] == 0 { return None; }
        Some([(m[0] / dims[0] as f64) as f32, (m[1] / dims[1] as f64) as f32, (m[2] / dims[0] as f64) as f32, (m[3] / dims[1] as f64) as f32])
    }).collect()
}

/// One-click regions: `kind` is "subject", "sky" or "people" (Background is Subject, inverted).
#[tauri::command]
pub async fn select_region(app: tauri::AppHandle, file_id: i64, kind: String) -> Result<crate::t_edit_select::Selection, String> {
    let dir = select_models_dir(&app);
    let file = crate::t_sqlite::AFile::get_file_info(file_id)?.ok_or("Photo not found")?;
    let path = file.file_path.clone().filter(|p| !p.is_empty()).ok_or("Photo has no path")?;
    let orientation = file.e_orientation.unwrap_or(1) as i32;
    let preview = t_image::get_or_create_preview_image(file_id, &path, orientation).await?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::t_edit_select::prepare(&dir, file_id, &preview)?;
        let raw = t_image::get_image_dimensions(&path).unwrap_or((file.width.unwrap_or(0), file.height.unwrap_or(0)));
        let faces = face_boxes_as_fractions(file_id, raw, orientation);
        crate::t_edit_select::select_region(&dir, file_id, &kind, &faces)
    }).await.map_err(|e| e.to_string())?
}

// ---- Automask Auto Balance (LAP-107) ----

/// The photo as edited but without any Automask or curves, at most 1600 px: what Auto measures.
async fn photo_without_automask(file_id: i64, picasa: &serde_json::Value) -> Result<image::RgbImage, String> {
    let mut tools = picasa.clone();
    if let Some(o) = tools.as_object_mut() { o.remove("local"); o.remove("curves"); }
    let jpeg = crate::t_edit_recipe::render_draft(file_id, tools, Some(1600)).await?;
    Ok(image::load_from_memory(&jpeg).map_err(|e| e.to_string())?.to_rgb8())
}

/// A selection's grey PNG (data URL) as a 0..1 map the size of `w` x `h`.
fn selection_map(png: &str, w: u32, h: u32) -> Result<Vec<f32>, String> {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.decode(png.split_once(',').map_or(png, |(_, b)| b)).map_err(|e| e.to_string())?;
    let grey = image::load_from_memory(&data).map_err(|e| e.to_string())?.to_luma8();
    Ok(image::imageops::resize(&grey, w, h, image::imageops::FilterType::Triangle).pixels().map(|p| p[0] as f32 / 255.0).collect())
}

/// Auto Balance: the photo's own plan (t_edit_balance) as Automask entries, masks saved. `picasa` is the
/// editor's current tool list (its Automask entries are left out of what is measured).
/// Returns {"entries": [...], "mood": bool}.
#[tauri::command]
pub async fn automask_balance(app: tauri::AppHandle, face_state: State<'_, t_face::FaceState>, file_id: i64, picasa: serde_json::Value)
    -> Result<serde_json::Value, String> {
    let dir = select_models_dir(&app);
    let file = crate::t_sqlite::AFile::get_file_info(file_id)?.ok_or("Photo not found")?;
    let path = file.file_path.clone().filter(|p| !p.is_empty()).ok_or("Photo has no path")?;
    let orientation = file.e_orientation.unwrap_or(1) as i32;
    let img = photo_without_automask(file_id, &picasa).await?;
    let (w, h) = img.dimensions();
    let raw = t_image::get_image_dimensions(&path).unwrap_or((file.width.unwrap_or(0), file.height.unwrap_or(0)));
    let library = face_boxes_as_fractions(file_id, raw, orientation);
    // Faces the library does not have yet (a folder not face-scanned, a turned head): the face finder.
    let found: Vec<[f32; 4]> = {
        let mut engine = face_state.0.lock().map_err(|e| e.to_string())?;
        if !engine.is_loaded() { let _ = engine.load_models(&app); }
        if engine.is_loaded() {
            engine.detect_boxes(&image::DynamicImage::ImageRgb8(img.clone())).unwrap_or_default().iter()
                .map(|b| [b.x / w as f32, b.y / h as f32, b.width / w as f32, b.height / h as f32]).collect()
        } else { Vec::new() }
    };
    let faces = crate::t_edit_balance::merge_faces(&library, &found);
    let preview = t_image::get_or_create_preview_image(file_id, &path, orientation).await?;
    let photo = path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // The selection model's sky and people (none when it is not installed: the brightness map still works).
        let (sky, people) = match crate::t_edit_select::prepare(&dir, file_id, &preview) {
            Ok(_) => {
                let sky = crate::t_edit_select::select_region(&dir, file_id, "sky", &library).ok()
                    .and_then(|s| selection_map(&s.png, w, h).ok());
                let people = if faces.is_empty() { None } else {
                    let points = crate::t_edit_balance::people_points(&faces).into_iter()
                        .map(|(x, y)| crate::t_edit_select::Point { x, y, label: 1 }).collect();
                    crate::t_edit_select::select_points(&dir, file_id, points).ok().and_then(|s| selection_map(&s.png, w, h).ok())
                };
                (sky, people)
            }
            Err(_) => (None, None),
        };
        let (planned, mood) = crate::t_edit_balance::plan(&img, sky.as_deref(), people.as_deref(), &faces);
        let mut entries = Vec::new();
        for p in planned {
            let mask = if p.region == "whole" { None } else {
                let png = crate::t_edit_balance::mask_png(&p.mask, w, h)?;
                Some(crate::t_edit_mask::save(Path::new(&photo), &png, raw, 0.0, false, serde_json::json!({"kind": "auto-balance", "region": p.region}))?)
            };
            entries.push(p.values.entry(p.region, mask.as_deref()));
        }
        Ok(serde_json::json!({"entries": entries, "mood": mood}))
    }).await.map_err(|e| e.to_string())?
}

/// Auto for the area being picked: slider values by Auto Balance's rules. `png` is the mask layer
/// (grey, any size; none = the whole photo), `region` what was picked (sky, people, subject, ...).
#[tauri::command]
pub async fn automask_auto(file_id: i64, picasa: serde_json::Value, png: Option<String>, inverted: bool, region: String)
    -> Result<serde_json::Value, String> {
    let img = photo_without_automask(file_id, &picasa).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let (w, h) = img.dimensions();
        let mut m = match png { Some(p) => selection_map(&p, w, h)?, None => vec![1.0; (w * h) as usize] };
        if inverted { for v in m.iter_mut() { *v = 1.0 - *v; } }
        let l: Vec<f32> = img.pixels().map(|p| (p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114) / 255.0).collect();
        let base = crate::t_edit_local::base_layer(&l, w as usize, h as usize);
        let kind = match region.as_str() {
            "sky" => "sky",
            "people" | "subject" => "people",
            _ => {
                let med = base.iter().zip(&m).filter(|(_, w)| **w > 0.5).map(|(b, _)| *b).sum::<f32>()
                    / m.iter().filter(|w| **w > 0.5).count().max(1) as f32;
                if med < 0.45 { "dark" } else { "bright" }
            }
        };
        let v = crate::t_edit_balance::auto_values(&base, &l, &m, kind);
        Ok(serde_json::json!({"shadows": v.shadows, "highlights": v.highlights, "whites": v.whites, "blacks": v.blacks}))
    }).await.map_err(|e| e.to_string())?
}

/// The editor's live preview of an unsaved Picasa tool list (an effect's Amount slider), as a
/// JPEG data URL; nothing is saved (LAP-087).
#[tauri::command]
pub async fn render_edit_draft(file_id: i64, picasa: serde_json::Value, preview_size: Option<u32>) -> Result<String, String> {
    use base64::Engine;
    let data = crate::t_edit_recipe::render_draft(file_id, picasa, preview_size).await?;
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(data)))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFileMetadataUpdate {
    pub file_ids: Vec<i64>,
    pub is_favorite: Option<bool>,
    pub rating: Option<i32>,
    pub culling_flag: Option<i32>,
    pub rotate_delta: Option<i32>,
    pub comment: Option<String>,
    pub is_hidden: Option<bool>,
}

#[tauri::command]
pub async fn batch_update_file_metadata(params: BatchFileMetadataUpdate) -> Result<usize, String> {
    run_command(move || {
        let mut res = AFile::batch_update_metadata(
            &params.file_ids,
            params.is_favorite,
            params.rating,
            params.culling_flag,
            params.rotate_delta,
            params.comment.as_deref(),
        )
        .map_err(|e| format!("Error while updating file metadata: {}", e))?;
        if let Some(is_hidden) = params.is_hidden {
            res += AFile::set_hidden_batch(&params.file_ids, is_hidden)
                .map_err(|e| format!("Error while updating file hidden state: {}", e))?;
        }
        if params.rating.is_some() || params.comment.is_some() {
            for file_id in &params.file_ids {
                let _ = crate::t_xmp::sync_file_xmp(*file_id);
            }
        }
        Ok(res)
    }).await
}

// tag

#[tauri::command]
pub fn get_tag_group_name(id: i64) -> Result<String, String> {
    crate::t_tag_groups::get_name(id)
}

#[tauri::command]
pub async fn get_tag_groups() -> Result<Vec<crate::t_tag_groups::TagGroup>, String> {
    crate::t_tag_groups::get_all()
}

#[tauri::command]
pub fn save_tag_group(id: Option<i64>, name: &str) -> Result<i64, String> {
    crate::t_tag_groups::save(id, name)
}

#[tauri::command]
pub fn reorder_tag_groups(ids: Vec<i64>) -> Result<(), String> {
    crate::t_tag_groups::reorder(&ids)
}

#[tauri::command]
pub fn delete_tag_group(id: i64) -> Result<(), String> {
    crate::t_tag_groups::delete(id)
}

#[tauri::command]
pub fn move_tags_to_group(tag_ids: Vec<i64>, group_id: i64) -> Result<(), String> {
    crate::t_tag_groups::move_tags(&tag_ids, group_id)
}

/// get all tags
#[tauri::command]
pub async fn get_all_tags(sort: i64) -> Result<Vec<ATag>, String> {
    ATag::get_all(sort)
        .map_err(|e| format!("Error while getting all tags: {}", e))
}

#[tauri::command]
pub async fn get_tag_counts() -> Result<HashMap<i64, i64>, String> {
    ATag::get_counts()
        .map_err(|e| format!("Error while getting tag counts: {}", e))
}

/// get tag name by id
#[tauri::command]
pub fn get_tag_name(tag_id: i64, include_group: Option<bool>) -> Result<String, String> {
    ATag::get_name(tag_id, include_group.unwrap_or(false)).map_err(|e| format!("Error while getting tag name: {}", e))
}

/// create a new tag
#[tauri::command]
pub fn create_tag(name: &str, group_id: Option<i64>) -> Result<ATag, String> {
    ATag::add(name, group_id).map_err(|e| format!("Error while creating tag: {}", e))
}

/// rename a tag
#[tauri::command]
pub fn rename_tag(tag_id: i64, new_name: &str) -> Result<usize, String> {
    ATag::rename(tag_id, new_name).map_err(|e| format!("Error while renaming tag: {}", e))
}

/// delete a tag
#[tauri::command]
pub fn delete_tag(tag_id: i64) -> Result<usize, String> {
    ATag::delete(tag_id).map_err(|e| format!("Error while deleting tag: {}", e))
}

/// get all tags for a specific file
#[tauri::command]
pub async fn get_tags_for_file(file_id: i64) -> Result<Vec<ATag>, String> {
    ATag::get_tags_for_file(file_id)
        .map_err(|e| format!("Error while getting tags for file: {}", e))
}

/// add a tag to a file
#[tauri::command]
pub fn add_tag_to_file(file_id: i64, tag_id: i64) -> Result<(), String> {
    ATag::add_tag_to_file(file_id, tag_id)
        .map_err(|e| format!("Error while adding tag to file: {}", e))?;
    let _ = crate::t_xmp::sync_file_xmp(file_id);
    Ok(())
}

/// remove a tag from a file
#[tauri::command]
pub fn remove_tag_from_file(file_id: i64, tag_id: i64) -> Result<usize, String> {
    let res = ATag::remove_tag_from_file(file_id, tag_id)
        .map_err(|e| format!("Error while removing tag from file: {}", e))?;
    let _ = crate::t_xmp::sync_file_xmp(file_id);
    Ok(res)
}

#[tauri::command]
pub fn get_tag_selection_counts(file_ids: Vec<i64>) -> Result<Vec<ATagSelectionCount>, String> {
    ATag::get_selection_counts(&file_ids)
        .map_err(|e| format!("Error while getting tag selection counts: {}", e))
}

#[tauri::command]
pub async fn apply_tags_to_files(
    file_ids: Vec<i64>,
    add_tag_ids: Vec<i64>,
    remove_tag_ids: Vec<i64>,
) -> Result<Vec<ATagFileState>, String> {
    run_command(move || {
        let res = ATag::apply_to_files(&file_ids, &add_tag_ids, &remove_tag_ids)
            .map_err(|e| format!("Error while applying tags to files: {}", e))?;
        for file_id in &file_ids {
            let _ = crate::t_xmp::sync_file_xmp(*file_id);
        }
        Ok(res)
    }).await
}

// calendar

/// get camera's taken dates
#[tauri::command]
pub async fn get_taken_dates(sort: i64) -> Result<Vec<(String, i64)>, String> {
    AFile::get_taken_dates(sort)
        .map_err(|e| format!("Error while getting taken dates: {}", e))
}

// camera

/// get a file's camera make and model info
#[tauri::command]
pub async fn get_camera_info(sort: i64) -> Result<Vec<ACamera>, String> {
    ACamera::get_from_db(sort).map_err(|e| format!("Error while getting camera info: {}", e))
}

/// get a file's lens make and model info
#[tauri::command]
pub async fn get_lens_info(sort: i64) -> Result<Vec<ALens>, String> {
    ALens::get_from_db(sort).map_err(|e| format!("Error while getting lens info: {}", e))
}

// location

/// get a file's location info
#[tauri::command]
pub async fn get_location_info(sort: i64) -> Result<Vec<ALocation>, String> {
    ALocation::get_from_db(sort).map_err(|e| format!("Error while getting location info: {}", e))
}

#[tauri::command]
pub async fn get_gps_map_points(
    params: t_sqlite::QueryParams,
) -> Result<Vec<t_sqlite::AGpsMapPoint>, String> {
    run_command(move || {
        t_sqlite::AGpsMapPoint::get_map_points_from_db(&params)
            .map_err(|e| format!("Error while getting GPS map points: {}", e))
    }).await
}

// settings

/// get package info
#[tauri::command]
pub fn get_package_info() -> t_utils::PackageInfo {
    t_utils::PackageInfo::new(GIT_COMMIT_HASH, BUILD_UNIX_TIME)
}

/// get the build time
#[tauri::command]
pub fn get_build_time() -> u64 {
    BUILD_UNIX_TIME
}

/// get db file info
#[tauri::command]
pub fn get_storage_file_info() -> Result<t_utils::FileInfo, String> {
    // Get the database file path
    let db_file_path = t_storage::get_current_db_path()
        .map_err(|e| format!("Failed to get the database file path: {}", e))?;

    match t_utils::FileInfo::new(&db_file_path) {
        Ok(info) => Ok(info),
        Err(e) => Err(format!("Failed to get the database file size: {}", e)),
    }
}

// image search

/// check ai status
#[tauri::command]
pub fn check_ai_status(state: State<t_ai::AiState>) -> String {
    AFile::check_ai_status(&state)
}

#[tauri::command]
pub fn get_image_search_model_status() -> t_ai::ImageSearchModelStatus {
    t_ai::ImageSearchModelStatus::default()
}

#[tauri::command]
pub async fn set_image_search_model(
    app_handle: AppHandle,
    model: i64,
) -> Result<t_ai::ImageSearchModelStatus, String> {
    if model != 0 {
        return Err("Only English photo search is supported".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<t_ai::AiState>();
        let mut ai_engine = state.0.lock().map_err(|e| e.to_string())?;
        ai_engine.set_text_model(&app_handle, t_ai::ImageSearchTextModel::from_i64(model))?;
        Ok(ai_engine.model_status(&app_handle))
    }).await.map_err(|e| e.to_string())?
}

/// generate embedding for a file
#[tauri::command]
pub async fn generate_embedding(app_handle: AppHandle, file_id: i64) -> Result<String, String> {
    run_command(move || {
        let state = app_handle.state::<t_ai::AiState>();
        AFile::generate_embedding(&state, file_id)
    }).await
}

// search similar images
#[tauri::command]
pub async fn search_similar_images(app_handle: AppHandle, params: ImageSearchParams) -> Result<Vec<AFile>, String> {
    run_command(move || {
        let state = app_handle.state::<t_ai::AiState>();
        AFile::search_similar_images(&state, params)
            .map_err(|e| format!("Error while searching similar images: {}", e))
    }).await
}

#[tauri::command]
pub async fn similar_start_scan(
    app_handle: tauri::AppHandle,
    scope_key: String,
    source_version: i64,
    similarity_threshold: f32,
    params: Option<QueryParams>,
    collection_id: Option<i64>,
    file_ids: Option<Vec<i64>>,
) -> Result<(), String> {
    run_command(move || {
        let state = app_handle.state::<t_similar::SimilarState>();
        t_similar::start_scan(
            app_handle.clone(),
            state,
            scope_key,
            source_version,
            similarity_threshold,
            params,
            collection_id,
            file_ids,
        )
    }).await
}

#[tauri::command]
pub async fn similar_get_scan_status(app_handle: AppHandle) -> Result<t_similar::SimilarScanStatus, String> {
    run_command(move || {
        Ok(t_similar::get_status(app_handle.state::<t_similar::SimilarState>()))
    }).await
}

#[tauri::command]
pub fn similar_cancel_scan(state: State<t_similar::SimilarState>) {
    t_similar::cancel_scan(state)
}

#[tauri::command]
pub async fn similar_get_eligible_count(
    params: Option<QueryParams>,
    collection_id: Option<i64>,
    file_ids: Option<Vec<i64>>,
) -> Result<u64, String> {
    run_command(move || {
        t_similar::eligible_count(params, collection_id, file_ids)
    }).await
}

#[tauri::command]
pub async fn similar_list_groups(scope_key: String, limit: i64, offset: i64) -> Result<serde_json::Value, String> {
    run_command(move || {
        t_similar::list_groups(&scope_key, limit, offset)
    }).await
}

#[tauri::command]
pub async fn similar_get_overview(scope_key: String) -> Result<serde_json::Value, String> {
    run_command(move || {
        t_similar::get_overview(&scope_key)
    }).await
}

#[tauri::command]
pub async fn similar_get_group(group_id: i64, scope_key: String) -> Result<serde_json::Value, String> {
    run_command(move || {
        t_similar::get_group(group_id, &scope_key)
    }).await
}

#[tauri::command]
pub async fn similar_set_keep(group_id: i64, file_id: i64, scope_key: String) -> Result<(), String> {
    run_command(move || {
        t_similar::set_keep(group_id, file_id, &scope_key)
    }).await
}

#[tauri::command]
pub async fn similar_has_scan(scope_key: String) -> Result<bool, String> {
    run_command(move || {
        t_similar::has_scan(&scope_key)
    }).await
}

// face recognition

/// index faces for all images in the current library
#[tauri::command]
pub fn index_faces(
    app_handle: tauri::AppHandle,
    state: State<t_face::FaceState>,
    cancel_state: State<t_face::FaceIndexCancellation>,
    status_state: State<t_face::FaceIndexingStatus>,
    progress_state: State<t_face::FaceIndexProgressState>,
    cluster_epsilon: Option<f32>,
) -> Result<(), String> {
    if !t_advanced_ai::background_enabled() {
        return Err("Enable Process library in background to index faces".to_string());
    }
    t_face::run_face_indexing(
        app_handle,
        (*state).clone(),
        (*cancel_state).clone(),
        (*status_state).clone(),
        (*progress_state).clone(),
        cluster_epsilon,
    )
}

/// get face indexing stats
#[tauri::command]
pub async fn get_face_stats() -> Result<t_face::FaceStats, String> {
    let mut trace = crate::t_protocol::ThumbnailTrace::new(0, "query_face_stats");
    let (total, processed, unprocessed, faces) = t_sqlite::Face::get_stats_full()
        .map_err(|e| format!("Error while getting face stats: {}", e))?;
    trace.mark("done", 0);

    Ok(t_face::FaceStats {
        total,
        processed,
        unprocessed,
        faces,
    })
}

/// cancel face indexing
#[tauri::command]
pub fn cancel_face_index(state: State<t_face::FaceIndexCancellation>) -> Result<(), String> {
    state.0.store(true, std::sync::atomic::Ordering::Release);

    Ok(())
}

/// reset all faces (delete all faces and persons)
#[tauri::command]
pub async fn reset_faces() -> Result<(), String> {
    run_command(move || {
        t_sqlite::Face::reset_all().map_err(|e| format!("Error while resetting faces: {}", e))
    }).await
}

/// check if face indexing is running, return (is_running, progress)
#[tauri::command]
pub async fn is_face_indexing(
    status_state: State<'_, t_face::FaceIndexingStatus>,
    progress_state: State<'_, t_face::FaceIndexProgressState>,
) -> Result<(bool, Option<t_face::FaceIndexProgress>), String> {
    let is_running = *status_state.0.lock().unwrap();
    let progress = if is_running {
        Some(progress_state.0.lock().unwrap().clone())
    } else {
        None
    };
    Ok((is_running, progress))
}

/// get all persons with face counts
#[tauri::command]
pub async fn get_persons(sort: i64) -> Result<Vec<Person>, String> {
    Person::get_all(sort).map_err(|e| format!("Error while getting persons: {}", e))
}

/// Get a page of persons with face counts.
#[tauri::command]
pub async fn get_persons_page(request: PersonPageRequest) -> Result<PersonPage, String> {
    // People searches must not hold the window thread while cached face images
    // are being delivered through its custom protocol.
    tauri::async_runtime::spawn_blocking(move || Person::get_page(&request)
        .map_err(|e| format!("Error while getting persons page: {}", e)))
        .await.map_err(|e| e.to_string())?
}

/// rename a person
#[tauri::command]
pub fn rename_person(person_id: i64, name: String) -> Result<usize, String> {
    Person::rename(person_id, &name).map_err(|e| format!("Error while renaming person: {}", e))
}

/// delete a person
#[tauri::command]
pub fn delete_person(person_id: i64) -> Result<usize, String> {
    Person::delete(person_id).map_err(|e| format!("Error while deleting person: {}", e))
}

/// merge a person into another
#[tauri::command]
pub async fn merge_person(target_id: i64, source_id: i64) -> Result<(), String> {
    run_command(move || {
        Person::merge(target_id, source_id)
    }).await
}

/// get faces for a file
#[tauri::command]
pub async fn get_faces_for_file(file_id: i64) -> Result<Vec<t_sqlite::Face>, String> {
    t_sqlite::Face::get_for_file(file_id)
        .map_err(|e| format!("Error while getting faces for file: {}", e))
}

/// Face box per photo for a person, as (file_id, bbox_json) pairs.
#[tauri::command]
pub async fn get_person_face_boxes(person_id: i64) -> Result<Vec<(i64, String, i64, bool)>, String> {
    t_sqlite::Face::boxes_for_person(person_id)
        .map_err(|e| format!("Error while getting person face boxes: {}", e))
}

/// Picasa-style suggestions: give named people embeddings, then match unconfirmed faces.
#[tauri::command]
pub async fn compute_face_suggestions(
    app_handle: tauri::AppHandle,
    state: State<'_, t_face::FaceState>,
    threshold: Option<f32>,
) -> Result<serde_json::Value, String> {
    let face_state = (*state).clone();
    tauri::async_runtime::spawn_blocking(move || {
        let conn = t_sqlite::open_conn()?;
        let mut engine = face_state.0.lock().map_err(|e| e.to_string())?;
        engine.load_models(&app_handle)?;
        let seed = crate::t_face_suggest::seed_named_embeddings(&conn, Some(&mut engine))?;
        drop(engine);
        let suggest = crate::t_face_suggest::compute_suggestions(
            &conn,
            threshold.unwrap_or(crate::t_face_suggest::DEFAULT_THRESHOLD),
        )?;
        Ok(serde_json::json!({ "seed": seed, "suggest": suggest }))
    })
    .await
    .map_err(|e| format!("Failed to run face suggestions: {}", e))?
}

/// Confirm a person's pending face suggestions (all when face_ids is omitted).
/// Picasa-style: confirming a face also confirms near-identical suggestions (cascade).
/// Learning from the new faces runs separately (refresh_person_suggestions) so a tick
/// returns at once. Returns { files: file ids of every face confirmed, added: 0 }.
#[tauri::command]
pub async fn confirm_face_suggestions(person_id: i64, face_ids: Option<Vec<i64>>, cascade_threshold: Option<f32>) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = t_sqlite::open_conn()?;
        let files = match face_ids {
            Some(ids) => {
                let threshold = cascade_threshold.unwrap_or(crate::t_face_suggest::CASCADE_THRESHOLD);
                crate::t_face_suggest::confirm_with_cascade(&conn, person_id, &ids, threshold)?
            },
            None => {
                crate::t_face_suggest::confirm(&conn, person_id, None)?;
                Vec::new()
            }
        };
        Ok(serde_json::json!({ "files": files, "added": 0 }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Re-check one person's matching against their current confirmed faces (run in the
/// background when the person is opened). Returns the file ids that gained a suggestion.
#[tauri::command]
pub async fn refresh_person_suggestions(person_id: i64) -> Result<Vec<i64>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = t_sqlite::open_conn()?;
        crate::t_face_suggest::refresh_person(&conn, person_id, crate::t_face_suggest::DEFAULT_THRESHOLD)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Undo an "x": forget those rejections and re-run the person's matching.
/// Returns how many suggestions the person gained.
#[tauri::command]
pub async fn undo_reject_face_suggestions(person_id: i64, face_ids: Vec<i64>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = t_sqlite::open_conn()?;
        crate::t_face_suggest::unreject(&conn, person_id, &face_ids)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Confirm faces from the person's ignored list (it was them after all).
#[tauri::command]
pub async fn confirm_ignored_faces(person_id: i64, face_ids: Vec<i64>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = t_sqlite::open_conn()?;
        crate::t_face_suggest::confirm_ignored(&conn, person_id, &face_ids)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A person's ignored faces as (file_id, face_id, bbox json).
#[tauri::command]
pub async fn get_person_ignored_faces(person_id: i64) -> Result<Vec<(i64, i64, String)>, String> {
    let conn = t_sqlite::open_conn()?;
    if person_id == -1 {
        return conn.prepare("SELECT f.file_id,f.id,f.bbox FROM faces f JOIN face_ignores i ON i.face_id=f.id WHERE f.bbox IS NOT NULL ORDER BY f.file_id,f.id")
            .map_err(|e| e.to_string())?
            .query_map([], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string());
    }
    crate::t_face_suggest::ignored_for_person(&conn, person_id)
}

/// Undo a global Picasa ignore without changing the face's person or suggestion.
#[tauri::command]
pub async fn restore_globally_ignored_faces(face_ids: Vec<i64>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut conn = t_sqlite::open_conn()?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let mut count = 0;
        for id in face_ids {
            count += tx.execute("DELETE FROM face_ignores WHERE face_id=?1", [id]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(count)
    }).await.map_err(|e| e.to_string())?
}

/// Reject a person's pending face suggestions (all when face_ids is omitted).
#[tauri::command]
pub async fn reject_face_suggestions(person_id: i64, face_ids: Option<Vec<i64>>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = t_sqlite::open_conn()?;
        crate::t_face_suggest::reject(&conn, person_id, face_ids.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "Not this person" on a confirmed face (Picasa's right-click): take it off the person
/// and remember the rejection so it is never suggested for them again.
#[tauri::command]
pub async fn exclude_faces_from_person(person_id: i64, face_ids: Vec<i64>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = t_sqlite::open_conn()?;
        crate::t_face_suggest::exclude_confirmed(&conn, person_id, &face_ids)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Get a single person's face thumbnail (Base64 encoded).
#[tauri::command]
pub async fn get_person_thumbnail(person_id: i64) -> Result<Option<String>, String> {
    t_sqlite::Person::get_thumbnail(person_id)
        .map_err(|e| format!("Error while getting person thumbnail: {}", e))
}

// ----------------------------------------------------------------------------
// Deduplication Commands
// ----------------------------------------------------------------------------

#[tauri::command]
pub async fn dedup_start_scan(
    app_handle: tauri::AppHandle,
    params: Option<crate::t_sqlite::QueryParams>,
    collection_id: Option<i64>,
    file_ids: Option<Vec<i64>>,
) -> Result<(), String> {
    run_command(move || {
        let state = app_handle.state::<crate::t_dedup::DedupState>();
        crate::t_dedup::start_scan(app_handle.clone(), state, params, collection_id, file_ids)
    }).await
}

#[tauri::command]
pub async fn dedup_get_scan_status(app_handle: AppHandle) -> Result<crate::t_dedup::DedupScanStatus, String> {
    run_command(move || {
        let state = app_handle.state::<crate::t_dedup::DedupState>();
        let mut status = state.status.lock().map_err(|e| e.to_string())?.clone();
        status.is_scanning = state.is_scanning.load(std::sync::atomic::Ordering::SeqCst);
        Ok(status)
    }).await
}

#[tauri::command]
pub fn dedup_cancel_scan(
    state: tauri::State<'_, crate::t_dedup::DedupState>,
) -> Result<(), String> {
    state
        .cancel_flag
        .store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub async fn dedup_list_groups(
    page: u32,
    page_size: u32,
    sort_by: String, // E.g., "size_desc", "count_desc"
    filter: String,  // E.g., "all", "unreviewed"
) -> Result<Vec<crate::t_dedup::DedupGroup>, String> {
    run_command(move || {
        crate::t_dedup::list_groups(page, page_size, &sort_by, &filter)
    }).await
}

#[tauri::command]
pub async fn dedup_get_overview() -> Result<crate::t_dedup::DedupOverview, String> {
    run_command(move || {
        crate::t_dedup::get_overview()
    }).await
}

#[tauri::command]
pub async fn dedup_set_keep(group_id: i64, file_id: i64) -> Result<(), String> {
    run_command(move || {
        crate::t_dedup::set_keep(group_id, file_id)
    }).await
}

#[tauri::command]
pub async fn dedup_delete(
    request: crate::t_dedup::DedupDeleteRequest,
) -> Result<crate::t_dedup::DedupDeleteResult, String> {
    tauri::async_runtime::spawn_blocking(move || crate::t_dedup::delete(request))
        .await
        .map_err(|e| format!("Failed to run dedup delete: {}", e))?
}

// ----------------------------------------------------------------------------
// Backup / Restore Commands
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn get_db_storage_info() -> Result<Vec<t_storage::DbStorageInfo>, String> {
    t_storage::get_db_storage_info()
}

#[tauri::command]
pub async fn backup_catalogue(dest_path: String) -> Result<t_storage::BackupResult, String> {
    tauri::async_runtime::spawn_blocking(move || t_storage::catalogue::backup(&dest_path))
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn parse_backup_file(path: String) -> Result<t_storage::BackupMetaData, String> {
    run_command(move || {
        t_storage::parse_backup_file(&path)
    }).await
}

#[tauri::command]
pub async fn restore_catalogue(backup_path: String, entry_name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || t_storage::catalogue::stage_restore(&backup_path, &entry_name))
        .await.map_err(|e| e.to_string())?
}

// ----------------------------------------------------------------------------
// Scheduler / Cooperative Yielding Commands
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn report_ui_interaction(source: Option<String>) {
    let src = match source.as_deref() {
        Some("scroll") | Some("wheel") => crate::scheduler::InteractionSource::Scroll,
        Some("mouse") | Some("mousemove") | Some("pointermove") | Some("drag") => {
            crate::scheduler::InteractionSource::Mouse
        }
        Some("key") | Some("keydown") | Some("keypress") => crate::scheduler::InteractionSource::Key,
        Some("touch") | Some("touchmove") => crate::scheduler::InteractionSource::Touch,
        Some("window") => crate::scheduler::InteractionSource::Window,
        _ => crate::scheduler::InteractionSource::Custom,
    };
    crate::scheduler::record_interaction(src);
}

#[tauri::command]
pub fn set_ui_interaction_active(active: bool) {
    crate::scheduler::set_interaction_active(active);
}

#[cfg(test)]
mod revert_tests {
    use super::has_saved_edits;

    #[test]
    fn picasaoriginals_copy_brings_back_the_original_bytes() {
        let dir = std::env::temp_dir().join(format!("lap-revert-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("IMG_0001.jpg");
        std::fs::write(&photo, b"original bytes").unwrap();
        assert!(!crate::t_image::has_picasaoriginals_backup(&photo).unwrap());
        assert!(!crate::t_image::restore_from_picasaoriginals(&photo).unwrap(), "nothing to restore yet");
        crate::t_image::ensure_picasaoriginals_backup(&photo).unwrap();
        std::fs::write(&photo, b"edited bytes, saved over the photo").unwrap();
        assert!(crate::t_image::has_picasaoriginals_backup(&photo).unwrap());
        assert!(crate::t_image::restore_from_picasaoriginals(&photo).unwrap());
        assert_eq!(std::fs::read(&photo).unwrap(), b"original bytes");
        // the copy stays, so a later edit and revert still finds it
        assert!(dir.join(".picasaoriginals").join("IMG_0001.jpg").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_recipe_or_auto_enhance_counts_as_saved_edits() {
        assert!(!has_saved_edits(None));
        assert!(!has_saved_edits(Some("")));
        assert!(!has_saved_edits(Some(r#"{"recipe":null,"auto_enhance":false,"history":[{"step":"Crop"}]}"#)));
        assert!(has_saved_edits(Some(r#"{"recipe":{"rotate":90}}"#)));
        assert!(has_saved_edits(Some(r#"{"auto_enhance":true,"auto_enhance_preset":2}"#)));
    }
}
