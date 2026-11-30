use tauri::AppHandle;
use tauri::menu::{Menu, MenuEvent, MenuItem};
use tauri::tray::TrayIconBuilder;

use crate::commands::clean;
use crate::windows;

const OPEN: &str = "open";
const CLEAN_CLIPBOARD: &str = "clean-clipboard";
const QUIT: &str = "quit";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, OPEN, "Open Mikasa", true, None::<&str>)?,
            &MenuItem::with_id(app, CLEAN_CLIPBOARD, "Clean clipboard", true, None::<&str>)?,
            &MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Mikasa")
        .menu(&menu)
        .on_menu_event(on_menu_event);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id.as_ref() {
        OPEN => windows::show_main(app),
        CLEAN_CLIPBOARD => clean::clean_in_background(app),
        QUIT => app.exit(0),
        _ => {}
    }
}
