use std::ffi::OsString;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::commands::clean;
use crate::events::FilesOpened;
use crate::state::AppState;
use crate::windows;

#[derive(Debug, PartialEq, Eq)]
pub enum CliCommand {
    Open(Vec<PathBuf>),
    CleanClipboard,
}

/// Reads `mikasa [--clean-clipboard] [files]`; argv[0] is skipped and unknown flags are ignored.
pub fn parse(args: impl Iterator<Item = OsString>, cwd: &Path) -> CliCommand {
    let mut paths = Vec::new();
    for arg in args.skip(1) {
        if arg == "--clean-clipboard" {
            return CliCommand::CleanClipboard;
        }
        if !arg.to_string_lossy().starts_with('-') {
            paths.push(cwd.join(arg));
        }
    }
    CliCommand::Open(paths)
}

/// Keeps the files of the first launch until the window asks for them.
pub fn handle_first_launch(app: &AppHandle, command: CliCommand) {
    match command {
        CliCommand::Open(paths) => app.state::<AppState>().set_startup_files(paths),
        CliCommand::CleanClipboard => clean::clean_in_background(app),
    }
}

pub fn handle_second_instance(app: &AppHandle, args: Vec<String>, cwd: String) {
    match parse(args.into_iter().map(OsString::from), Path::new(&cwd)) {
        CliCommand::Open(paths) => {
            log::debug!("received {} file(s) from another instance", paths.len());
            if !paths.is_empty()
                && let Err(error) = (FilesOpened { paths }).emit(app)
            {
                log::error!("Could not send opened files to the window: {error}");
            }
            windows::show_main(app);
        }
        CliCommand::CleanClipboard => clean::clean_in_background(app),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> CliCommand {
        let args = ["mikasa"].iter().chain(args).map(OsString::from);
        parse(args, Path::new("/work"))
    }

    #[test]
    fn collects_files_and_resolves_relative_paths() {
        assert_eq!(
            run(&["a.png", "/abs/b.pdf", "../c.txt"]),
            CliCommand::Open(vec![
                PathBuf::from("/work/a.png"),
                PathBuf::from("/abs/b.pdf"),
                PathBuf::from("/work/../c.txt"),
            ])
        );
    }

    #[test]
    fn clean_clipboard_flag_wins() {
        assert_eq!(
            run(&["a.png", "--clean-clipboard"]),
            CliCommand::CleanClipboard
        );
    }

    #[test]
    fn ignores_unknown_flags() {
        assert_eq!(
            run(&["--verbose", "a.png"]),
            CliCommand::Open(vec![PathBuf::from("/work/a.png")])
        );
    }

    #[test]
    fn no_arguments_opens_nothing() {
        assert_eq!(run(&[]), CliCommand::Open(Vec::new()));
    }
}
