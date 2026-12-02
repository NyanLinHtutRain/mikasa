use super::jobs::check_folder;
use super::{blocking, preview};
use crate::clipboard::{self, Cleaned, ClipboardAccess, Content};
use crate::events::CleanDone;
use crate::platform::{PasteSupport, Platform};
use crate::state::AppState;
use mikasa_clean::{Input, Options, Style};
use mikasa_core::detect::inspect;
use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::jobs::JobId;
use mikasa_core::operations::OptionValues;
use mikasa_core::output::OutputLocation;
use mikasa_core::settings::{CleanStyle, Settings};
use mikasa_engines::pandoc::{self, CleanDocx};
use serde::Deserialize;
use specta::Type;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State, async_runtime};
use tauri_plugin_notification::NotificationExt;
use tauri_specta::Event;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

const CLEANED: &str = "Clipboard cleaned. Paste it anywhere.";
const PASTE_YOURSELF: &str = if cfg!(target_os = "macos") {
    "Cleaned. Press Cmd+V to paste."
} else {
    "Cleaned. Press Ctrl+V to paste."
};
const EMPTY: &str = "The clipboard has no text to clean. Copy some text and try again.";
const NOTHING_TO_SAVE: &str = "There is nothing to save. Paste some text first.";
const CHOOSE_FOLDER: &str = "Choose a folder to save the Word file in.";
const STAGED_HTML: &str = "Clean Paste.html";
const RTF_TIMEOUT: Duration = Duration::from_secs(30);

/// Content pasted into the Clean Paste screen, with the options chosen there.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanRequest {
    html: Option<String>,
    text: String,
    style: CleanStyle,
    font: Option<String>,
    font_size: Option<f32>,
}

impl CleanRequest {
    fn clean(&self) -> Option<Cleaned> {
        self.clean_as(self.style)
    }
    fn clean_as(&self, clean_style: CleanStyle) -> Option<Cleaned> {
        let options = Options {
            style: style(clean_style),
            font: self.font.clone(),
            font_size: self.font_size,
        };
        let from_html = self
            .html
            .as_ref()
            .and_then(|html| cleaned_with(Input::Html(html.clone()), &options));
        from_html.or_else(|| cleaned_with(Input::Text(self.text.clone()), &options))
    }
}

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

/// Cleans the clipboard in place without pasting.
#[tauri::command]
#[specta::specta]
pub async fn clean_clipboard(app: AppHandle) -> CleanDone {
    let done = clean_and_describe(&app).await;
    emit(&app, &done);
    done
}

/// What the Clean Paste screen shows for pasted content; `None` when it has no text.
#[tauri::command]
#[specta::specta]
pub async fn clean_input(request: CleanRequest) -> Result<Option<Cleaned>, ErrorInfo> {
    blocking(move || Ok(request.clean())).await
}

/// Cleans pasted content and writes it to the clipboard; returns `false` when it has no text.
#[tauri::command]
#[specta::specta]
pub async fn copy_cleaned(
    app: AppHandle,
    request: CleanRequest,
    plain_only: bool,
) -> Result<bool, ErrorInfo> {
    blocking(move || {
        let state = app.state::<AppState>();
        state
            .clipboard
            .with(|context| copy_into(context, &request, plain_only))?
    })
    .await
}

/// Whether the Clean Paste hotkey can paste for the user on this system.
#[tauri::command]
#[specta::specta]
pub fn paste_support(state: State<'_, AppState>) -> PasteSupport {
    state.platform.can_paste()
}

/// Cleans the clipboard for the tray item and `--clean-clipboard`, then shows the result as a notification.
pub fn clean_in_background(app: &AppHandle) {
    let app = app.clone();
    async_runtime::spawn(async move {
        let done = clean_and_describe(&app).await;
        emit(&app, &done);
        notify(&app, &done.message);
    });
}

/// Cleans the clipboard and pastes it into the focused app, for the hotkey.
pub fn clean_and_paste(app: &AppHandle) {
    let app = app.clone();
    async_runtime::spawn(async move {
        let started = Instant::now();
        let mut done = clean_and_describe(&app).await;
        let pasted = done.cleaned && {
            let state = app.state::<AppState>();
            paste(&state.platform, &state.paste_guide_shown)
        };
        log::info!("Clean Paste took {} ms", started.elapsed().as_millis());
        if done.cleaned && !pasted {
            done.message = PASTE_YOURSELF.into();
        }
        emit(&app, &done);
        if !pasted {
            notify(&app, &done.message);
        }
    });
}

/// Returns whether the keystroke was sent; the first refusal on a system with a permission prompt shows it.
fn paste(platform: &impl Platform, guide_shown: &AtomicBool) -> bool {
    match platform.can_paste() {
        PasteSupport::Ready => match platform.paste() {
            Ok(()) => true,
            Err(error) => {
                log::warn!("Clean Paste could not paste: {error}");
                false
            }
        },
        PasteSupport::NeedsPermission => {
            if !guide_shown.swap(true, Ordering::Relaxed) {
                platform.request_paste_permission();
            }
            false
        }
        PasteSupport::Unavailable => false,
    }
}

fn notify(app: &AppHandle, message: &str) {
    let notice = app.notification().builder().title("Mikasa").body(message);
    if let Err(error) = notice.show() {
        log::warn!("could not show the Clean Paste notice: {error}");
    }
}

fn emit(app: &AppHandle, done: &CleanDone) {
    if let Err(error) = done.clone().emit(app) {
        log::error!("Could not send the Clean Paste result to the window: {error}");
    }
}

async fn clean_and_describe(app: &AppHandle) -> CleanDone {
    match clean(app).await {
        Ok(cleaned) => CleanDone {
            cleaned,
            message: if cleaned { CLEANED } else { EMPTY }.into(),
        },
        Err(error) => {
            log::warn!("Clean Paste failed: {} {:?}", error.code, error.details);
            CleanDone {
                cleaned: false,
                message: error.message,
            }
        }
    }
}

/// Returns whether the clipboard was rewritten.
async fn clean(app: &AppHandle) -> Result<bool, ErrorInfo> {
    let Some(input) = read_input(app).await? else {
        return Ok(false);
    };
    let writer = app.clone();
    blocking(move || {
        let state = writer.state::<AppState>();
        let settings = state.settings();
        state
            .clipboard
            .with(|context| clean_into(context, input, &settings))?
    })
    .await
}

async fn read_input(app: &AppHandle) -> Result<Option<Input>, ErrorInfo> {
    let reader = app.clone();
    let content = blocking(move || {
        let state = reader.state::<AppState>();
        state.clipboard.with(clipboard::read)
    })
    .await?;
    Ok(match content {
        None => None,
        Some(Content::Html(html)) => Some(Input::Html(html)),
        Some(Content::Text(text)) => Some(Input::Text(text)),
        Some(Content::Rtf(rtf)) => Some(Input::Html(rtf_to_html(app, &rtf).await?)),
    })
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

fn clean_into(
    clipboard: &impl ClipboardAccess,
    input: Input,
    settings: &Settings,
) -> Result<bool, ErrorInfo> {
    let Some(cleaned) = cleaned_with(input, &options(settings)) else {
        return Ok(false);
    };
    write(clipboard, cleaned)?;
    Ok(true)
}

fn copy_into(
    clipboard: &impl ClipboardAccess,
    request: &CleanRequest,
    plain_only: bool,
) -> Result<bool, ErrorInfo> {
    let Some(mut cleaned) = request.clean() else {
        return Ok(false);
    };
    if plain_only {
        cleaned.html = None;
    }
    write(clipboard, cleaned)?;
    Ok(true)
}

fn write(clipboard: &impl ClipboardAccess, cleaned: Cleaned) -> Result<(), ErrorInfo> {
    clipboard.write(cleaned).map_err(|details| ErrorInfo {
        code: "clipboardWriteFailed".into(),
        message: "Mikasa could not write to the clipboard. Try again.".into(),
        details: Some(details),
    })
}

fn cleaned_with(input: Input, options: &Options) -> Option<Cleaned> {
    let output = mikasa_clean::clean(input, options);
    if output.text.trim().is_empty() {
        return None;
    }
    Some(Cleaned {
        html: output.html,
        text: output.markdown.unwrap_or(output.text),
    })
}

fn options(settings: &Settings) -> Options {
    Options {
        style: style(settings.clean_style),
        font: settings.clean_font.clone(),
        font_size: settings.clean_font_size,
    }
}

fn style(style: CleanStyle) -> Style {
    match style {
        CleanStyle::RichText => Style::RichText,
        CleanStyle::PlainText => Style::PlainText,
        CleanStyle::Markdown => Style::Markdown,
    }
}

async fn rtf_to_html(app: &AppHandle, rtf: &str) -> Result<String, ErrorInfo> {
    let sidecars = app.state::<AppState>().sidecars.clone();
    let rtf_failed = |details| ErrorInfo {
        code: "rtfFailed".into(),
        message:
            "Mikasa could not read the rich text on the clipboard. Copy it again and try again."
                .into(),
        details,
    };
    let cancel = CancellationToken::new();
    let conversion = pandoc::rtf_to_html(&sidecars, rtf, &cancel);
    match timeout(RTF_TIMEOUT, conversion).await {
        Ok(Ok(html)) => Ok(html),
        Ok(Err(error @ OpError::EngineMissing(_))) => Err(ErrorInfo::from(&error)),
        Ok(Err(error)) => Err(rtf_failed(error.details())),
        Err(_) => Err(rtf_failed(Some("pandoc timed out".into()))),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::fake::FakeClipboard;
    use std::cell::Cell;

    struct FakePlatform {
        support: PasteSupport,
        pastes: Cell<u32>,
        prompts: Cell<u32>,
    }

    impl FakePlatform {
        fn new(support: PasteSupport) -> Self {
            Self {
                support,
                pastes: Cell::new(0),
                prompts: Cell::new(0),
            }
        }
    }

    impl Platform for FakePlatform {
        fn paste(&self) -> Result<(), String> {
            self.pastes.set(self.pastes.get() + 1);
            Ok(())
        }

        fn can_paste(&self) -> PasteSupport {
            self.support
        }

        fn request_paste_permission(&self) {
            self.prompts.set(self.prompts.get() + 1);
        }
        fn open_terminal(&self, _dir: &std::path::Path) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn pastes_when_the_system_allows_it() {
        let platform = FakePlatform::new(PasteSupport::Ready);
        assert!(paste(&platform, &AtomicBool::new(false)));
        assert_eq!(platform.pastes.get(), 1);
        assert_eq!(platform.prompts.get(), 0);
    }

    #[test]
    fn missing_permission_prompts_only_once() {
        let platform = FakePlatform::new(PasteSupport::NeedsPermission);
        let guide_shown = AtomicBool::new(false);
        assert!(!paste(&platform, &guide_shown));
        assert!(!paste(&platform, &guide_shown));
        assert_eq!(platform.prompts.get(), 1);
        assert_eq!(platform.pastes.get(), 0);
    }

    #[test]
    fn unavailable_paste_leaves_it_to_the_user() {
        let platform = FakePlatform::new(PasteSupport::Unavailable);
        assert!(!paste(&platform, &AtomicBool::new(false)));
        assert_eq!(platform.pastes.get(), 0);
        assert_eq!(platform.prompts.get(), 0);
    }
    fn run(input: Input, clean_style: CleanStyle) -> Option<Cleaned> {
        let clipboard = FakeClipboard::default();
        let settings = Settings {
            clean_style,
            ..Settings::default()
        };
        let preview = cleaned_with(input.clone(), &options(&settings));
        let rewritten = clean_into(&clipboard, input, &settings).unwrap();
        assert_eq!(rewritten, clipboard.written.borrow().is_some());
        let written = clipboard.written.take();
        assert_eq!(preview, written, "the preview shows what is written");
        written
    }
    #[test]
    fn rich_text_writes_html_and_plain_text() {
        let input = Input::Html("<p style=\"color:red\"><b>Hi</b></p>".into());
        let cleaned = run(input, CleanStyle::RichText).unwrap();
        assert_eq!(cleaned.html.as_deref(), Some("<p><strong>Hi</strong></p>"));
        assert_eq!(cleaned.text, "Hi");
    }
    #[test]
    fn plain_text_writes_text_only() {
        let input = Input::Html("<p><b>Hi</b></p>".into());
        let cleaned = run(input, CleanStyle::PlainText).unwrap();
        assert_eq!(cleaned.html, None);
        assert_eq!(cleaned.text, "Hi");
    }
    #[test]
    fn markdown_writes_markdown_as_text() {
        let input = Input::Html("<h1>Hi</h1><p><b>there</b></p>".into());
        let cleaned = run(input, CleanStyle::Markdown).unwrap();
        assert_eq!(cleaned.html, None);
        assert_eq!(cleaned.text, "# Hi\n\n**there**");
    }
    #[test]
    fn html_without_text_leaves_the_clipboard_alone() {
        let input = Input::Html("<p><span style=\"color:red\"></span></p>".into());
        assert_eq!(run(input, CleanStyle::RichText), None);
    }
    #[test]
    fn font_settings_reach_the_cleaner() {
        let settings = Settings {
            clean_font: Some("Georgia".into()),
            clean_font_size: Some(12.0),
            ..Settings::default()
        };
        let options = options(&settings);
        assert_eq!(options.style, Style::RichText);
        assert_eq!(options.font.as_deref(), Some("Georgia"));
        assert_eq!(options.font_size, Some(12.0));
    }

    fn request(html: Option<&str>, text: &str, style: CleanStyle) -> CleanRequest {
        CleanRequest {
            html: html.map(Into::into),
            text: text.into(),
            style,
            font: None,
            font_size: None,
        }
    }

    fn copy(request: &CleanRequest, plain_only: bool) -> (bool, Option<Cleaned>) {
        let clipboard = FakeClipboard::default();
        let copied = copy_into(&clipboard, request, plain_only).unwrap();
        (copied, clipboard.written.take())
    }

    #[test]
    fn pasted_html_wins_over_its_text() {
        let request = request(Some("<p><b>Rich</b></p>"), "Plain", CleanStyle::RichText);
        let cleaned = request.clean().unwrap();
        assert_eq!(
            cleaned.html.as_deref(),
            Some("<p><strong>Rich</strong></p>")
        );
        assert_eq!(cleaned.text, "Rich");
    }

    #[test]
    fn blank_html_falls_back_to_markdown_text() {
        let request = request(Some("<div><br></div>"), "# Title", CleanStyle::RichText);
        let cleaned = request.clean().unwrap();
        assert_eq!(cleaned.html.as_deref(), Some("<h1>Title</h1>"));
    }

    #[test]
    fn style_and_font_reach_the_output() {
        let mut request = request(None, "# Title", CleanStyle::RichText);
        request.font = Some("Georgia".into());
        request.font_size = Some(14.0);
        let html = request.clean().unwrap().html.unwrap();
        assert!(html.contains("Georgia") && html.contains("14"), "{html}");
        request.style = CleanStyle::PlainText;
        assert_eq!(request.clean().unwrap().html, None);
    }

    #[test]
    fn copying_rich_text_writes_html_and_text() {
        let request = request(Some("<p><b>Hi</b></p>"), "", CleanStyle::RichText);
        let (copied, written) = copy(&request, false);
        let written = written.unwrap();
        assert!(copied);
        assert_eq!(written.html.as_deref(), Some("<p><strong>Hi</strong></p>"));
        assert_eq!(written.text, "Hi");
    }

    #[test]
    fn copying_as_plain_text_writes_text_only() {
        let request = request(Some("<p><b>Hi</b></p>"), "", CleanStyle::RichText);
        let (copied, written) = copy(&request, true);
        assert!(copied);
        assert_eq!(
            written,
            Some(Cleaned {
                html: None,
                text: "Hi".into()
            })
        );
    }

    #[test]
    fn empty_content_writes_nothing() {
        let request = request(Some("<p> </p>"), "  ", CleanStyle::RichText);
        assert_eq!(request.clean(), None);
        assert_eq!(copy(&request, false), (false, None));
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
