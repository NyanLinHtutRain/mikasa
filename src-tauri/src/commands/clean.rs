use super::blocking;
use crate::clipboard::{self, Cleaned, ClipboardAccess, Content};
use crate::events::CleanDone;
use crate::platform::{PasteSupport, Platform};
use crate::state::AppState;
use mikasa_clean::{Input, Options, Style};
use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::settings::{CleanStyle, Settings};
use mikasa_engines::pandoc;
use serde::Deserialize;
use specta::Type;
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
const RTF_TIMEOUT: Duration = Duration::from_secs(30);

/// Content pasted into the Clean Paste screen, with the options chosen there.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanRequest {
    pub(super) html: Option<String>,
    pub(super) text: String,
    pub(super) style: CleanStyle,
    pub(super) font: Option<String>,
    pub(super) font_size: Option<f32>,
}

impl CleanRequest {
    fn clean(&self) -> Option<Cleaned> {
        self.clean_as(self.style)
    }
    pub(super) fn clean_as(&self, clean_style: CleanStyle) -> Option<Cleaned> {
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
}
