use log::LevelFilter;
use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_log::{Target, TargetKind};
use tauri_specta::{ErrorHandlingMode, collect_commands, collect_events};

use crate::commands::{files, jobs, settings, system};
use crate::events::JobUpdate;
use crate::state::AppState;

mod commands;
mod events;
mod paths;
mod state;

const BINDINGS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/bindings.ts");

fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            files::inspect_files,
            files::list_operations,
            files::list_families,
            jobs::start_job,
            jobs::cancel_job,
            jobs::list_jobs,
            jobs::answer_password,
            settings::get_settings,
            settings::set_settings,
            system::engine_availability,
            system::list_fonts,
            system::open_path,
            system::reveal_path,
        ])
        .events(collect_events![JobUpdate])
        .error_handling(ErrorHandlingMode::Result)
        .mocks()
}

/// Writes `ui/src/bindings.ts` from the commands and events above.
pub fn export_bindings() -> Result<(), specta_typescript::Error> {
    specta_builder().export(specta_typescript::Typescript::default(), BINDINGS_PATH)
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
        .plugin(log_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            let state = AppState::new(app.handle())?;
            let launch_at_login = state.settings().launch_at_login;
            app.manage(state);
            if let Err(error) = settings::apply_launch_at_login(app.handle(), launch_at_login) {
                log::warn!("could not apply launch at login: {error}");
            }
            log::info!("Mikasa {} started", app.package_info().version);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start Mikasa");
}
