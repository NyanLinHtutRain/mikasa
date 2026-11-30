//! Plain text input: pandoc has no plain text reader, so the text is wrapped in HTML.
use super::staged_name;
use mikasa_core::errors::OpError;
use std::fs;
use std::path::{Path, PathBuf};

/// Writes `input` to `folder` as HTML: blank lines separate paragraphs, line breaks are kept.
pub(super) fn to_html(input: &Path, folder: &Path) -> Result<PathBuf, OpError> {
    let text = String::from_utf8_lossy(&fs::read(input)?).into_owned();
    let path = staged_name(input, folder, "html");
    fs::write(&path, html(&text))?;
    Ok(path)
}

fn html(text: &str) -> String {
    let mut html = String::from("<html><head><meta charset=\"utf-8\"></head><body>\n");
    let mut paragraph: Vec<String> = Vec::new();
    for line in text.lines().chain([""]) {
        if line.trim().is_empty() {
            if !paragraph.is_empty() {
                html.push_str(&format!("<p>{}</p>\n", paragraph.join("<br>\n")));
                paragraph.clear();
            }
        } else {
            paragraph.push(escape(line));
        }
    }
    html.push_str("</body></html>\n");
    html
}

fn escape(line: &str) -> String {
    line.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_split_on_blank_lines_and_keep_line_breaks() {
        let html = html("Dear <Ann>,\r\n\r\n  \nFish & chips\nat noon\n");
        let body = "<p>Dear &lt;Ann&gt;,</p>\n<p>Fish &amp; chips<br>\nat noon</p>\n";
        assert!(html.contains(body), "{html}");
    }
}
