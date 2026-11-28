use tauri::Manager;

static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static TIMINGS: std::sync::Mutex<Vec<(&'static str, u128)>> = std::sync::Mutex::new(Vec::new());
static FINISHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn record(stage: &'static str) {
    let started = STARTED.get_or_init(std::time::Instant::now);
    if let Ok(mut timings) = TIMINGS.lock() {
        if timings.len() < 16 { timings.push((stage, started.elapsed().as_millis())); }
    }
}

pub(crate) fn is_finished() -> bool {
    FINISHED.load(std::sync::atomic::Ordering::Acquire)
}

fn finish() {
    if FINISHED.swap(true, std::sync::atomic::Ordering::AcqRel) { return; }
    record("ready");
    // One bounded local record per launch; no photo names, paths or contents.
    if let (Ok(dir), Ok(timings)) = (crate::t_config::get_app_data_dir(), TIMINGS.lock()) {
        if let Ok(bytes) = serde_json::to_vec(&serde_json::json!({
            "pid": std::process::id(), "stages_ms": &*timings
        })) {
            let _ = std::fs::write(dir.join("startup-timing.json"), bytes);
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartupStage { Opening, Preparing, Presenting }

fn show_progress(window: &tauri::WebviewWindow, step: u8, status: &str) {
    record(match step { 2 => "opening", 3 => "preparing", 4 => "presenting", _ => "painted" });
    if let Some(splash) = window.app_handle().get_webview_window("startup") {
        let _ = splash.eval(format!(
            "document.getElementById('startup-status').textContent={};document.documentElement.style.setProperty('--startup-progress','{}%');document.getElementById('startup-progress').setAttribute('aria-valuenow','{}');",
            serde_json::to_string(status).unwrap(), step * 20, step));
    }
}

// Flush the submitted photo surface before removing the startup card.
#[cfg(windows)]
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmFlush() -> i32;
    fn DwmSetWindowAttribute(hwnd: *mut std::ffi::c_void, attribute: u32, value: *const i32, size: u32) -> i32;
}

#[cfg(windows)]
fn cloak(window: &tauri::WebviewWindow, concealed: bool) -> Result<(), String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let value = i32::from(concealed);
    // A cloaked window still paints at its restored size without appearing on the desktop.
    let result = unsafe { DwmSetWindowAttribute(hwnd.0, 13 /* DWMWA_CLOAK */, &value, 4) };
    if result < 0 { return Err(format!("Startup window cloak failed: {result:#x}")); }
    Ok(())
}

#[tauri::command]
pub fn startup_library_loading(window: tauri::WebviewWindow, stage: Option<StartupStage>) -> Result<(), String> {
    if window.label() != "main" { return Err("Startup belongs to the main window".into()); }
    match stage.unwrap_or(StartupStage::Opening) {
        StartupStage::Opening => show_progress(&window, 2, "Opening your photo library…"),
        StartupStage::Preparing => show_progress(&window, 3, "Preparing your view…"),
        StartupStage::Presenting => {
            if let Some(splash) = window.app_handle().get_webview_window("startup") {
                let _ = splash.set_always_on_top(true);
                #[cfg(windows)]
                cloak(&window, true)?;
            }
            show_progress(&window, 4, "Showing your library…");
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn startup_finished(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "main" { return Err("Startup belongs to the main window".into()); }
    // A restored non-maximized window has no resize event to request its initial native paint.
    crate::native_grid::repaint_first_frame(&window);
    // Maximization can queue a native retile after the page has positioned its rows.
    // Keep secondary work behind that visible frame, without trapping a failed renderer.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while crate::native_grid::first_frame_pending() && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    show_progress(&window, 5, "Ready");
    // Let the bar's 180 ms transition reach 100% before dismissing the card.
    tokio::time::sleep(std::time::Duration::from_millis(220)).await;
    #[cfg(windows)]
    {
        // Present may return before DWM has composed the frame under the card.
        unsafe { let _ = DwmFlush(); }
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let main = window.clone();
    window.run_on_main_thread(move || {
        // Submit both visibility changes in one UI turn, with no compositor wait between them.
        let splash = main.app_handle().get_webview_window("startup");
        #[cfg(windows)]
        let concealed = splash.as_ref().map(|splash| cloak(splash, true)).unwrap_or(Ok(()));
        #[cfg(not(windows))]
        let concealed: Result<(), String> = Ok(());
        #[cfg(windows)]
        let revealed = cloak(&main, false);
        #[cfg(not(windows))]
        let revealed: Result<(), String> = Ok(());
        let dismissed = splash
            .map(|splash| splash.destroy().map_err(|error| error.to_string())).unwrap_or(Ok(()));
        let _ = sender.send(concealed.and(revealed).and(dismissed));
    }).map_err(|error| error.to_string())?;
    receiver.await.map_err(|error| error.to_string())??;
    finish();
    Ok(())
}
