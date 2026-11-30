use std::error::Error;
use std::fs;

use log::LevelFilter;
use mikasa_core::edit::{ImageEdit, MediaRanges, PageEdit};
use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_log::{Target, TargetKind};
use tauri_specta::{ErrorHandlingMode, collect_commands, collect_events};

use crate::commands::{actions, clean, files, jobs, preview, settings, system};
use crate::events::{CleanDone, FilesOpened, JobUpdate};
use crate::state::AppState;

mod cli;
mod clipboard;
mod commands;
mod events;
mod hotkey;
mod moving;
mod paths;
mod platform;
mod state;
mod tray;
mod windows;

const BINDINGS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/bindings.ts");

fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            actions::list_actions,
            actions::run_action,
            clean::clean_clipboard,
            clean::paste_support,
            clean::preview_clean,
            files::inspect_files,
            files::list_operations,
            files::list_families,
            files::take_startup_files,
            jobs::start_job,
            jobs::cancel_job,
            jobs::list_jobs,
            jobs::answer_password,
            preview::preview_image,
            preview::pdf_page_count,
            preview::pdf_thumbnail,
            preview::preview_media,
            preview::media_waveform,
            settings::get_settings,
            settings::set_settings,
            system::about_info,
            system::engine_availability,
            system::list_fonts,
            system::open_path,
            system::reveal_path,
        ])
        .events(collect_events![JobUpdate, FilesOpened, CleanDone])
        .typ::<ImageEdit>()
        .typ::<MediaRanges>()
        .typ::<PageEdit>()
        .error_handling(ErrorHandlingMode::Result)
        .mocks()
}

/// Writes `ui/src/bindings.ts` from the commands and events above.
pub fn export_bindings() -> Result<(), Box<dyn Error>> {
    let fresh = std::env::temp_dir().join(format!("mikasa-bindings-{}.ts", std::process::id()));
    specta_builder().export(specta_typescript::Typescript::default(), &fresh)?;
    let bindings = fs::read(&fresh)?;
    fs::remove_file(&fresh)?;
    // Rewriting an unchanged file makes Vite reload the window and drop its state.
    if fs::read(BINDINGS_PATH).ok().as_ref() != Some(&bindings) {
        fs::write(BINDINGS_PATH, bindings)?;
    }
    Ok(())
}

fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let level = if cfg!(debug_assertions) {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    };
    tauri_plugin_log::Builder::new()
        .targets([
            Target::new(TargetKind::Stdout),
            Target::new(TargetKind::LogDir { file_name: None }),
        ])
        .level(LevelFilter::Info)
        .level_for("mikasa_app", level)
        .level_for("mikasa_core", level)
        .build()
}

pub fn run() {
    let builder = specta_builder();
    #[cfg(debug_assertions)]
    export_bindings().expect("failed to export ui/src/bindings.ts");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(
            cli::handle_second_instance,
        ))
        .plugin(log_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(hotkey::plugin())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            let handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = preview::clear_previews(&handle) {
                    log::warn!("could not clear old previews: {error}");
                }
            });
            let state = AppState::new(app.handle())?;
            let settings = state.settings();
            app.manage(state);
            let cwd = std::env::current_dir()?;
            cli::handle_first_launch(app.handle(), cli::parse(std::env::args_os(), &cwd));
            tray::create(app.handle())?;
            if let Err(error) =
                settings::apply_launch_at_login(app.handle(), settings.launch_at_login)
            {
                log::warn!("could not apply launch at login: {error}");
            }
            if let Err(error) =
                hotkey::replace(app.handle(), None, settings.clean_hotkey.as_deref())
            {
                log::warn!(
                    "could not register the Clean Paste hotkey: {:?}",
                    error.details
                );
            }
            log::info!("Mikasa {} started", app.package_info().version);
            Ok(())
        })
        .on_window_event(windows::on_window_event)
        .build(tauri::generate_context!())
        .expect("failed to start Mikasa")
        .run(windows::on_run_event);
}
