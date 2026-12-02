use std::error::Error;
use std::fs;

use log::LevelFilter;
use mikasa_core::edit::{ImageEdit, MediaRanges, PageEdit};
use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_log::{Target, TargetKind};
use tauri_specta::{ErrorHandlingMode, collect_commands, collect_events};

use crate::commands::{
    actions, clean, clean_docx, files, float, jobs, preview, settings, system, update,
};
use crate::events::{CleanDone, FilesOpened, JobUpdate, UpdateAvailable};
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
            clean::clean_input,
            clean::copy_cleaned,
            clean_docx::save_cleaned_docx,
            files::inspect_files,
            files::list_operations,
            files::list_families,
            files::take_startup_files,
            float::float_preview,
            jobs::start_job,
            jobs::cancel_job,
            jobs::list_jobs,
            jobs::answer_password,
            jobs::continue_job,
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
            update::pending_update,
            update::install_update,
        ])
        .events(collect_events![
            JobUpdate,
            FilesOpened,
            CleanDone,
            UpdateAvailable
        ])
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

/// The app's config, assets and capabilities, generated once so tests can reuse them.
fn context<R: tauri::Runtime>() -> tauri::Context<R> {
    tauri::generate_context!()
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
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(hotkey::plugin())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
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
            update::watch(app.handle().clone());
            log::info!("Mikasa {} started", app.package_info().version);
            Ok(())
        })
        .on_window_event(windows::on_window_event)
        .build(context())
        .expect("failed to start Mikasa")
        .run(windows::on_run_event);
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD_SCRIPT: &str = include_str!("../build.rs");
    const MAIN_CAPABILITY: &str = include_str!("../capabilities/main.json");
    const FLOAT_CAPABILITY: &str = include_str!("../capabilities/float.json");

    fn command_names() -> Vec<String> {
        let path = std::env::temp_dir().join(format!("mikasa-acl-{}.ts", std::process::id()));
        specta_builder()
            .export(specta_typescript::Typescript::default(), &path)
            .unwrap();
        let bindings = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        bindings
            .split("case \"")
            .filter_map(|rest| rest.split_once("\": return mockCommandHandler"))
            .map(|(name, _)| name.to_string())
            .collect()
    }

    fn granted(capability: &str) -> Vec<String> {
        let capability: serde_json::Value = serde_json::from_str(capability).unwrap();
        capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|permission| permission.as_str().map(String::from))
            .collect()
    }

    #[test]
    fn every_command_is_in_the_app_manifest_and_granted_to_one_kind_of_window() {
        let names = command_names();
        assert!(names.contains(&"float_preview".to_string()), "{names:?}");
        let mut permissions = granted(MAIN_CAPABILITY);
        permissions.extend(granted(FLOAT_CAPABILITY));
        for name in names {
            assert!(
                BUILD_SCRIPT.contains(&format!("\"{name}\"")),
                "add {name} to src-tauri/build.rs"
            );
            let permission = format!("allow-{}", name.replace('_', "-"));
            let grants = permissions.iter().filter(|&p| *p == permission).count();
            assert_eq!(grants, 1, "grant {permission} in src-tauri/capabilities");
        }
    }

    #[test]
    fn float_windows_may_only_preview_drag_move_and_close() {
        assert_eq!(
            granted(FLOAT_CAPABILITY),
            [
                "allow-float-preview",
                "drag:allow-start-drag",
                "core:window:allow-start-dragging",
                "core:window:allow-close"
            ]
        );
        let float: serde_json::Value = serde_json::from_str(FLOAT_CAPABILITY).unwrap();
        assert_eq!(float["windows"], serde_json::json!(["float-*"]));
    }

    fn invoke(app: &tauri::App<tauri::test::MockRuntime>, label: &str, cmd: &str) -> bool {
        let webview = app.get_webview_window(label).unwrap_or_else(|| {
            tauri::WebviewWindowBuilder::new(app, label, Default::default())
                .build()
                .unwrap()
        });
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        let request = tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url.parse().unwrap(),
            body: tauri::ipc::InvokeBody::default(),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_string(),
        };
        tauri::test::get_ipc_response(&webview, request).is_ok()
    }

    #[test]
    fn float_windows_are_refused_the_main_window_commands() {
        let app = tauri::test::mock_builder()
            .invoke_handler(tauri::generate_handler![actions::list_actions])
            .build(context())
            .unwrap();
        assert!(invoke(&app, "main", "list_actions"));
        assert!(!invoke(&app, "float-0", "list_actions"));
    }
}
