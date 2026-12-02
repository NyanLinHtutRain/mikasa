use super::clean::CleanRequest;
use super::jobs::check_folder;
use super::{blocking, preview};
use crate::state::AppState;
use mikasa_core::detect::inspect;
use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::jobs::JobId;
use mikasa_core::operations::OptionValues;
use mikasa_core::output::OutputLocation;
use mikasa_core::settings::{CleanStyle, Settings};
use mikasa_engines::pandoc::CleanDocx;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager};
const NOTHING_TO_SAVE: &str = "There is nothing to save. Paste some text first.";
const CHOOSE_FOLDER: &str = "Choose a folder to save the Word file in.";
const STAGED_HTML: &str = "Clean Paste.html";
/// Saves pasted content as a Word file with a job and returns its id.
#[tauri::command]
#[specta::specta]
pub async fn save_cleaned_docx(
    app: AppHandle,
    request: CleanRequest,
    output_folder: Option<PathBuf>,
) -> Result<JobId, ErrorInfo> {
    let state = app.state::<AppState>();
    let settings = state.settings();
    let parent = preview::preview_dir(&app).map_err(|error| ErrorInfo::from(&error))?;
    let checked = output_folder.clone();
    let staged = blocking(move || {
        check_destination(checked.as_deref(), &settings)?;
        check_folder(checked)?;
        stage_html(&parent, &request)
    })
    .await?;
    let ids = state
        .runner
        .start_with(
            Arc::new(CleanDocx::new()),
            vec![inspect(&staged)],
            OptionValues::default(),
            state.settings(),
            output_folder,
        )
        .map_err(|error| ErrorInfo::from(&error))?;
    ids.into_iter()
        .next()
        .ok_or_else(|| ErrorInfo::from(&OpError::Unsupported))
}

fn plain_error(code: &str, message: &str) -> ErrorInfo {
    ErrorInfo {
        code: code.into(),
        message: message.into(),
        details: None,
    }
}

/// Without a chosen or saved folder the Word file would land in the app's staging folder.
fn check_destination(folder: Option<&Path>, settings: &Settings) -> Result<(), ErrorInfo> {
    match (folder, &settings.output_location) {
        (None, OutputLocation::NextToOriginal) => Err(plain_error("folderRequired", CHOOSE_FOLDER)),
        _ => Ok(()),
    }
}

/// Writes the rich result as `Clean Paste.html` in a fresh folder under `parent` and returns its path.
fn stage_html(parent: &Path, request: &CleanRequest) -> Result<PathBuf, ErrorInfo> {
    let html = request
        .clean_as(CleanStyle::RichText)
        .and_then(|cleaned| cleaned.html)
        .ok_or_else(|| plain_error("nothingToSave", NOTHING_TO_SAVE))?;
    let io = |error| ErrorInfo::from(&OpError::Io(error));
    fs::create_dir_all(parent).map_err(io)?;
    let folder = tempfile::Builder::new()
        .prefix("clean-paste-")
        .tempdir_in(parent)
        .map_err(io)?
        .keep();
    let path = folder.join(STAGED_HTML);
    fs::write(&path, html).map_err(io)?;
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn request(html: Option<&str>, text: &str, style: CleanStyle) -> CleanRequest {
        CleanRequest {
            html: html.map(Into::into),
            text: text.into(),
            style,
            font: None,
            font_size: None,
        }
    }

    #[test]
    fn staging_writes_the_rich_html_with_borders_in_a_fresh_folder() {
        let parent = tempfile::tempdir().unwrap();
        let request = request(None, "| a | b |\n| 1 |", CleanStyle::PlainText);
        let first = stage_html(parent.path(), &request).unwrap();
        let second = stage_html(parent.path(), &request).unwrap();
        assert_ne!(first.parent(), second.parent());
        assert_eq!(first.file_name().unwrap(), STAGED_HTML);
        let html = fs::read_to_string(&first).unwrap();
        assert!(html.contains("<table border=\"1\""), "{html}");
        assert_eq!(
            inspect(&first).format,
            Some(mikasa_core::catalog::Format::Html)
        );
    }

    #[test]
    fn staging_refuses_content_without_text() {
        let parent = tempfile::tempdir().unwrap();
        let error = stage_html(parent.path(), &request(None, "  ", CleanStyle::RichText));
        assert_eq!(error.unwrap_err().message, NOTHING_TO_SAVE);
        assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 0);
    }

    #[test]
    fn saving_needs_a_folder_when_outputs_go_next_to_the_original() {
        let next_to_original = Settings::default();
        let in_folder = Settings {
            output_location: OutputLocation::Folder("/tmp".into()),
            ..Settings::default()
        };
        let chosen = Path::new("/tmp");
        assert_eq!(
            check_destination(None, &next_to_original)
                .unwrap_err()
                .message,
            CHOOSE_FOLDER
        );
        assert!(check_destination(Some(chosen), &next_to_original).is_ok());
        assert!(check_destination(None, &in_folder).is_ok());
    }
}
