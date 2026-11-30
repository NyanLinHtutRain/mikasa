use super::blocking;
use crate::clipboard::{self, Cleaned, ClipboardAccess, Content};
use crate::events::CleanDone;
use crate::state::AppState;
use mikasa_clean::{Input, Options, Style};
use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::settings::{CleanStyle, Settings};
use mikasa_engines::pandoc;
use std::time::Duration;
use tauri::{AppHandle, Manager, async_runtime};
use tauri_plugin_notification::NotificationExt;
use tauri_specta::Event;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
const CLEANED: &str = "Clipboard cleaned. Paste it anywhere.";
const EMPTY: &str = "The clipboard has no text to clean. Copy some text and try again.";
const RTF_TIMEOUT: Duration = Duration::from_secs(30);
/// Cleans the clipboard in place without pasting.
#[tauri::command]
#[specta::specta]
pub async fn clean_clipboard(app: AppHandle) -> CleanDone {
    clean_and_report(&app).await
}
/// Cleans the clipboard for the tray item and `--clean-clipboard`, then shows the result as a notification.
pub fn clean_in_background(app: &AppHandle) {
    let app = app.clone();
    async_runtime::spawn(async move {
        let done = clean_and_report(&app).await;
        let notice = app
            .notification()
            .builder()
            .title("Mikasa")
            .body(&done.message);
        if let Err(error) = notice.show() {
            log::warn!("could not show the Clean Paste notice: {error}");
        }
    });
}
async fn clean_and_report(app: &AppHandle) -> CleanDone {
    let done = match clean(app).await {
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
    };
    if let Err(error) = done.clone().emit(app) {
        log::error!("Could not send the Clean Paste result to the window: {error}");
    }
    done
}
/// Returns whether the clipboard was rewritten.
async fn clean(app: &AppHandle) -> Result<bool, ErrorInfo> {
    let reader = app.clone();
    let content = blocking(move || {
        let state = reader.state::<AppState>();
        state.clipboard.with(clipboard::read)
    })
    .await?;
    let input = match content {
        None => return Ok(false),
        Some(Content::Html(html)) => Input::Html(html),
        Some(Content::Text(text)) => Input::Text(text),
        Some(Content::Rtf(rtf)) => Input::Html(rtf_to_html(app, &rtf).await?),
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
fn clean_into(
    clipboard: &impl ClipboardAccess,
    input: Input,
    settings: &Settings,
) -> Result<bool, ErrorInfo> {
    let output = mikasa_clean::clean(input, &options(settings));
    if output.text.trim().is_empty() {
        return Ok(false);
    }
    let cleaned = Cleaned {
        html: output.html,
        text: output.markdown.unwrap_or(output.text),
    };
    clipboard.write(cleaned).map_err(|details| ErrorInfo {
        code: "clipboardWriteFailed".into(),
        message: "Mikasa could not write to the clipboard. Try again.".into(),
        details: Some(details),
    })?;
    Ok(true)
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
    fn run(input: Input, clean_style: CleanStyle) -> Option<Cleaned> {
        let clipboard = FakeClipboard::default();
        let settings = Settings {
            clean_style,
            ..Settings::default()
        };
        let rewritten = clean_into(&clipboard, input, &settings).unwrap();
        assert_eq!(rewritten, clipboard.written.borrow().is_some());
        clipboard.written.take()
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
