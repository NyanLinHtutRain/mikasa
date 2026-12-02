mod detect;
mod tables;
pub use detect::is_markdown;
pub use tables::fix as fix_tables;

use pulldown_cmark::{Event, Options, Parser, html};

/// Renders Markdown to HTML after repairing its tables, showing raw HTML in the source as literal text.
pub fn to_html(source: &str) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let fixed = tables::fix(source);
    let events = Parser::new_ext(&fixed, options).map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        event => event,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_common_syntax() {
        assert_eq!(
            to_html("# Title\n\nSome **bold** and ~~gone~~.\n\n| a | b |\n|---|---|\n| 1 | 2 |"),
            "<h1>Title</h1>\n<p>Some <strong>bold</strong> and <del>gone</del>.</p>\n<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody>\n<tr><td>1</td><td>2</td></tr>\n</tbody></table>\n"
        );
    }

    #[test]
    fn keeps_raw_html_as_text() {
        assert_eq!(
            to_html("Hi <script>x</script>\n\n<div>block</div>"),
            "<p>Hi &lt;script&gt;x&lt;/script&gt;</p>\n&lt;div&gt;block&lt;/div&gt;"
        );
    }
}
