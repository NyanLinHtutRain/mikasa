use super::{blocking, float, path_not_allowed};
use crate::moving;
use crate::platform::Platform;
use crate::state::AppState;
use clipboard_rs::Clipboard;
use mikasa_core::errors::ErrorInfo;
use mikasa_core::operations::Platform as Os;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ActionId {
    Share,
    Copy,
    Move,
    CopyPath,
    OpenTerminal,
    Float,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActionDescriptor {
    pub id: ActionId,
    pub label: String,
    /// Name of the lucide-react icon shown on the tile.
    pub icon: String,
}
/// Every action with its label, icon and the platforms it runs on (empty means all).
const ACTIONS: [(ActionId, &str, &str, &[Os]); 7] = [
    (ActionId::Share, "AirDrop", "Share", &[Os::Macos]),
    (ActionId::Share, "Share", "Share", &[Os::Windows]),
    (ActionId::Copy, "Copy", "Copy", &[]),
    (ActionId::Move, "Move", "FolderInput", &[]),
    (ActionId::CopyPath, "Copy path", "Link", &[]),
    (
        ActionId::OpenTerminal,
        "Open in Terminal",
        "SquareTerminal",
        &[],
    ),
    (ActionId::Float, "Float", "Pin", &[]),
];
fn actions_for(os: Os) -> Vec<ActionDescriptor> {
    ACTIONS
        .into_iter()
        .filter(|(_, _, _, platforms)| platforms.is_empty() || platforms.contains(&os))
        .map(|(id, label, icon, _)| ActionDescriptor {
            id,
            label: label.into(),
            icon: icon.into(),
        })
        .collect()
}
/// The file actions this system offers, for any selection.
#[tauri::command]
#[specta::specta]
pub fn list_actions() -> Vec<ActionDescriptor> {
    actions_for(Os::current())
}
/// Runs an action on the selected items. Returns their new paths after a move, otherwise nothing.
#[tauri::command]
#[specta::specta]
pub async fn run_action(
    app: AppHandle,
    window: WebviewWindow,
    action: ActionId,
    paths: Vec<PathBuf>,
) -> Result<Vec<PathBuf>, ErrorInfo> {
    blocking(move || {
        let state = app.state::<AppState>();
        if paths.is_empty()
            || !paths
                .iter()
                .all(|path| state.session_paths.is_selected(path))
        {
            return Err(path_not_allowed());
        }
        match action {
            ActionId::Copy => {
                let files = paths
                    .iter()
                    .map(|path| path.to_string_lossy().into())
                    .collect();
                copy_to_clipboard(&state, |clipboard| clipboard.set_files(files))?;
            }
            ActionId::CopyPath => {
                let text = paths
                    .iter()
                    .map(|path| path.to_string_lossy())
                    .collect::<Vec<_>>();
                copy_to_clipboard(&state, |clipboard| clipboard.set_text(text.join("\n")))?;
            }
            ActionId::OpenTerminal => open_terminal(&state, &paths[0])?,
            ActionId::Share => share(&state, &window, &paths)?,
            ActionId::Move => return move_with_dialogs(&app, &paths),
            ActionId::Float => float::open(&app, &state.floats, &paths)?,
        }
        Ok(Vec::new())
    })
    .await
}
fn copy_to_clipboard(
    state: &AppState,
    write: impl FnOnce(&clipboard_rs::ClipboardContext) -> clipboard_rs::Result<()>,
) -> Result<(), ErrorInfo> {
    state.clipboard.with(write)?.map_err(|error| ErrorInfo {
        code: "clipboardWriteFailed".into(),
        message: "Mikasa could not write to the clipboard. Try again.".into(),
        details: Some(error.to_string()),
    })
}
/// Opens the folder itself, or the folder a file is in.
fn open_terminal(state: &AppState, path: &Path) -> Result<(), ErrorInfo> {
    let dir = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    state.platform.open_terminal(dir).map_err(|details| ErrorInfo {
        code: "terminalFailed".into(),
        message: "Mikasa could not open a terminal. Check that a terminal app is installed and try again.".into(),
        details: Some(details),
    })
}
fn share(state: &AppState, window: &WebviewWindow, paths: &[PathBuf]) -> Result<(), ErrorInfo> {
    state.platform.share(window, paths).map_err(|details| ErrorInfo {
        code: "shareFailed".into(),
        message: "Mikasa could not open the share window. Check that the files still exist and try again.".into(),
        details: Some(details),
    })
}
/// Asks for a folder, then for confirmation; returns nothing when the user cancels either.
fn move_with_dialogs(app: &AppHandle, paths: &[PathBuf]) -> Result<Vec<PathBuf>, ErrorInfo> {
    let Some(folder) = app
        .dialog()
        .file()
        .set_title("Move to folder")
        .blocking_pick_folder()
        .and_then(|folder| folder.into_path().ok())
    else {
        return Ok(Vec::new());
    };
    let confirmed = app
        .dialog()
        .message(move_question(paths, &folder))
        .title("Move")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Move".into(),
            "Cancel".into(),
        ))
        .blocking_show();
    if !confirmed {
        return Ok(Vec::new());
    }
    moving::move_into(paths, &folder)
}
fn move_question(paths: &[PathBuf], folder: &Path) -> String {
    let name = |path: &Path| {
        path.file_name()
            .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
            .into_owned()
    };
    let items = match paths {
        [one] => format!("“{}”", name(one)),
        many => format!("{} items", many.len()),
    };
    format!("Move {items} to “{}”?", name(folder))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_move_copy_path_terminal_and_float_are_on_every_platform() {
        for os in [Os::Macos, Os::Windows, Os::Linux] {
            let ids: Vec<ActionId> = actions_for(os)
                .into_iter()
                .map(|action| action.id)
                .filter(|&id| id != ActionId::Share)
                .collect();
            assert_eq!(
                ids,
                [
                    ActionId::Copy,
                    ActionId::Move,
                    ActionId::CopyPath,
                    ActionId::OpenTerminal,
                    ActionId::Float
                ]
            );
        }
    }
    #[test]
    fn share_is_airdrop_on_macos_share_on_windows_and_hidden_on_linux() {
        let share_label = |os| {
            actions_for(os)
                .into_iter()
                .find(|action| action.id == ActionId::Share)
                .map(|action| action.label)
        };
        assert_eq!(share_label(Os::Macos).as_deref(), Some("AirDrop"));
        assert_eq!(share_label(Os::Windows).as_deref(), Some("Share"));
        assert_eq!(share_label(Os::Linux), None);
    }
    #[test]
    fn the_move_question_names_one_item_or_counts_several() {
        let folder = Path::new("/home/me/Archive");
        assert_eq!(
            move_question(&[PathBuf::from("/home/me/photo.jpg")], folder),
            "Move “photo.jpg” to “Archive”?"
        );
        let two = [PathBuf::from("/a/one.txt"), PathBuf::from("/a/two")];
        assert_eq!(move_question(&two, folder), "Move 2 items to “Archive”?");
    }
}
