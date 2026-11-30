use clipboard_rs::{Clipboard, ClipboardContent, ClipboardContext};
use mikasa_core::errors::ErrorInfo;
use std::sync::{Mutex, PoisonError};
/// What the clipboard holds, in the order Clean Paste prefers it.
#[derive(Debug, PartialEq, Eq)]
pub enum Content {
    Html(String),
    Rtf(String),
    Text(String),
}
/// What Clean Paste writes back; `html` always comes with its plain-text version.
#[derive(Debug, PartialEq, Eq)]
pub struct Cleaned {
    pub html: Option<String>,
    pub text: String,
}
pub trait ClipboardAccess {
    fn html(&self) -> Option<String>;
    fn rtf(&self) -> Option<String>;
    fn text(&self) -> Option<String>;
    fn write(&self, cleaned: Cleaned) -> Result<(), String>;
}
pub fn read(clipboard: &impl ClipboardAccess) -> Option<Content> {
    let present = |value: Option<String>| value.filter(|value| !value.trim().is_empty());
    present(clipboard.html())
        .map(Content::Html)
        .or_else(|| present(clipboard.rtf()).map(Content::Rtf))
        .or_else(|| present(clipboard.text()).map(Content::Text))
}
impl ClipboardAccess for ClipboardContext {
    fn html(&self) -> Option<String> {
        self.get_html().ok()
    }
    fn rtf(&self) -> Option<String> {
        self.get_rich_text().ok()
    }
    fn text(&self) -> Option<String> {
        self.get_text().ok()
    }
    fn write(&self, cleaned: Cleaned) -> Result<(), String> {
        let mut contents = Vec::new();
        if let Some(html) = cleaned.html {
            contents.push(ClipboardContent::Html(html));
        }
        contents.push(ClipboardContent::Text(cleaned.text));
        self.set(contents).map_err(|error| error.to_string())
    }
}
/// The system clipboard, opened on first use and kept open so X11 can still serve what Mikasa wrote.
#[derive(Default)]
pub struct SystemClipboard(Mutex<Option<ClipboardContext>>);
impl SystemClipboard {
    pub fn with<T>(&self, work: impl FnOnce(&ClipboardContext) -> T) -> Result<T, ErrorInfo> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let context = match slot.take() {
            Some(context) => context,
            None => ClipboardContext::new().map_err(|error| ErrorInfo {
                code: "clipboardUnavailable".into(),
                message: "Mikasa could not open the clipboard. Try again.".into(),
                details: Some(error.to_string()),
            })?,
        };
        Ok(work(slot.insert(context)))
    }
}
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    pub struct FakeClipboard {
        pub html: Option<&'static str>,
        pub rtf: Option<&'static str>,
        pub text: Option<&'static str>,
        pub written: RefCell<Option<Cleaned>>,
    }
    impl ClipboardAccess for FakeClipboard {
        fn html(&self) -> Option<String> {
            self.html.map(String::from)
        }
        fn rtf(&self) -> Option<String> {
            self.rtf.map(String::from)
        }
        fn text(&self) -> Option<String> {
            self.text.map(String::from)
        }
        fn write(&self, cleaned: Cleaned) -> Result<(), String> {
            *self.written.borrow_mut() = Some(cleaned);
            Ok(())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::fake::FakeClipboard;
    use super::*;
    #[test]
    fn html_comes_first() {
        let clipboard = FakeClipboard {
            html: Some("<b>hi</b>"),
            rtf: Some("{\\rtf1 hi}"),
            text: Some("hi"),
            ..FakeClipboard::default()
        };
        assert_eq!(read(&clipboard), Some(Content::Html("<b>hi</b>".into())));
    }
    #[test]
    fn rtf_comes_before_text() {
        let clipboard = FakeClipboard {
            rtf: Some("{\\rtf1 hi}"),
            text: Some("hi"),
            ..FakeClipboard::default()
        };
        assert_eq!(read(&clipboard), Some(Content::Rtf("{\\rtf1 hi}".into())));
    }
    #[test]
    fn text_is_the_last_choice() {
        let clipboard = FakeClipboard {
            text: Some("hi"),
            ..FakeClipboard::default()
        };
        assert_eq!(read(&clipboard), Some(Content::Text("hi".into())));
    }
    #[test]
    fn blank_formats_are_skipped() {
        let clipboard = FakeClipboard {
            html: Some(""),
            rtf: Some(" \n"),
            text: Some("hi"),
            ..FakeClipboard::default()
        };
        assert_eq!(read(&clipboard), Some(Content::Text("hi".into())));
    }
    #[test]
    fn nothing_to_read_without_text() {
        let clipboard = FakeClipboard {
            text: Some("\t"),
            ..FakeClipboard::default()
        };
        assert_eq!(read(&clipboard), None);
    }
}
