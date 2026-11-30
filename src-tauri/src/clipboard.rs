use tauri::AppHandle;

pub fn clean_clipboard(_app: &AppHandle) {
    // TODO(#20): clean the clipboard
    log::info!("Clean clipboard requested");
}
