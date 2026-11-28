//! Optional FFmpeg first-use notice and refresh. No automatic download or window.
use std::sync::{OnceLock, atomic::{AtomicBool, Ordering}};
use tauri::Emitter;

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
static NEEDED: AtomicBool = AtomicBool::new(false);
static DISMISSED: AtomicBool = AtomicBool::new(false);

fn notice_path() -> Result<std::path::PathBuf, String> {
    Ok(crate::t_config::get_app_data_dir()?.join("tools/ffmpeg-notice-dismissed.json"))
}

pub fn init(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
    DISMISSED.store(notice_path().is_ok_and(|p|p.is_file()), Ordering::Release);
}

pub fn needed() {
    if DISMISSED.load(Ordering::Acquire) { return; }
    if !NEEDED.swap(true, Ordering::AcqRel) {
        if let Some(app)=APP.get() { let _=app.emit("media-tool-needed", ()); }
    }
}

#[tauri::command]
pub fn media_tool_notice() -> bool {
    NEEDED.load(Ordering::Acquire) && !DISMISSED.load(Ordering::Acquire)
}

#[tauri::command]
pub fn media_tool_dismiss() -> Result<(), String> {
    let path=notice_path()?;
    std::fs::create_dir_all(path.parent().ok_or("Missing tool directory")?).map_err(|e|e.to_string())?;
    std::fs::write(path, b"{\"dismissed\":true}").map_err(|e|e.to_string())?;
    DISMISSED.store(true, Ordering::Release);
    NEEDED.store(false, Ordering::Release);
    Ok(())
}

pub async fn installed(app: &tauri::AppHandle) -> Result<(), String> {
    NEEDED.store(false, Ordering::Release);
    let _=app.emit("media-tools-ready", ());
    // Thumbnail failures are already memoised. Retry only affected failures,
    // sequentially, now that the optional decoder is available.
    let app=app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error)=crate::t_sqlite::AThumb::retry_media_tools(&app) {
            eprintln!("Optional media thumbnail refresh: {error}");
        }
    });
    Ok(())
}
