use super::blocking;
use crate::clipboard::{self, Cleaned, ClipboardAccess, Content};
use crate::events::CleanDone;
use crate::platform::{PasteSupport, Platform};
use crate::state::AppState;
use mikasa_clean::{Input, Options, Style};
use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::settings::{CleanStyle, Settings};
use mikasa_engines::pandoc;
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

/// Cleans the clipboard in place without pasting.
#[tauri::command]
#[specta::specta]
pub async fn clean_clipboard(app: AppHandle) -> CleanDone {
    let done = clean_and_describe(&app).await;
    emit(&app, &done);
    done
}

/// What Clean Paste would write for the current clipboard, which stays unchanged; `None` when it has no text.
#[tauri::command]
#[specta::specta]
pub async fn preview_clean(app: AppHandle) -> Result<Option<Cleaned>, ErrorInfo> {
    let Some(input) = read_input(&app).await? else {
        return Ok(None);
    };
    let settings = app.state::<AppState>().settings();
    blocking(move || Ok(cleaned(input, &settings))).await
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
    let Some(cleaned) = cleaned(input, settings) else {
        return Ok(false);
    };
    clipboard.write(cleaned).map_err(|details| ErrorInfo {
        code: "clipboardWriteFailed".into(),
        message: "Mikasa could not write to the clipboard. Try again.".into(),
        details: Some(details),
    })?;
    Ok(true)
}

fn cleaned(input: Input, settings: &Settings) -> Option<Cleaned> {
    let output = mikasa_clean::clean(input, &options(settings));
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
        style: match settings.clean_style {
            CleanStyle::RichText => Style::RichText,
            CleanStyle::PlainText => Style::PlainText,
            CleanStyle::Markdown => Style::Markdown,
        },
        font: settings.clean_font.clone(),
        font_size: settings.clean_font_size,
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
        let preview = cleaned(input.clone(), &settings);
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
}
