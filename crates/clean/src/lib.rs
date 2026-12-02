//! Clean Paste: turns messy clipboard HTML or text into clean structure. Pure, no I/O.

mod dom;
mod markdown;
mod normalize;
mod parse;
mod render;
mod sanitize;
mod source;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Html(String),
    /// Parsed as Markdown only when it looks like Markdown.
    Text(String),
    Markdown(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    RichText,
    PlainText,
    Markdown,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Options {
    pub style: Style,
    /// `None` leaves the font to the target app.
    pub font: Option<String>,
    /// In points; `None` leaves the size to the target app.
    pub font_size: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Only set for rich text output.
    pub html: Option<String>,
    pub text: String,
    /// Only set for Markdown output.
    pub markdown: Option<String>,
}

pub fn clean(input: Input, options: &Options) -> Output {
    let nodes = match input {
        Input::Html(html) => parse::html(&sanitize::html(&source::fix(&html))),
        Input::Markdown(text) => parse::html(&sanitize::html(&markdown::to_html(&text))),
        Input::Text(text) if markdown::is_markdown(&markdown::fix_tables(&text)) => {
            parse::html(&sanitize::html(&markdown::to_html(&text)))
        }
        Input::Text(text) => parse::text(&text),
    };
    let nodes = normalize::run(nodes);
    Output {
        html: (options.style == Style::RichText).then(|| render::html(&nodes, options)),
        text: render::text(&nodes),
        markdown: (options.style == Style::Markdown).then(|| render::markdown(&nodes)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_style_returns_text_only() {
        let options = Options {
            style: Style::PlainText,
            ..Options::default()
        };
        let output = clean(Input::Html("<p><b>Hi</b></p>".into()), &options);
        assert_eq!(output.html, None);
        assert_eq!(output.markdown, None);
        assert_eq!(output.text, "Hi");
    }

    #[test]
    fn markdown_style_returns_markdown_and_text() {
        let options = Options {
            style: Style::Markdown,
            font: Some("Inter".into()),
            ..Options::default()
        };
        let output = clean(
            Input::Html("<h1 style=\"color:red\">Hi</h1><p><b>there</b></p>".into()),
            &options,
        );
        assert_eq!(output.html, None);
        assert_eq!(output.markdown.as_deref(), Some("# Hi\n\n**there**"));
        assert_eq!(output.text, "Hi\n\nthere");
    }

    #[test]
    fn markdown_text_becomes_rich_text() {
        let output = clean(
            Input::Text(
                "## Steps\n\n1. Run `make`\n2. Read **all** of [it](https://x.org)\n\n```\nok\n```"
                    .into(),
            ),
            &Options::default(),
        );
        assert_eq!(
            output.html.as_deref(),
            Some(
                "<h2>Steps</h2>\n<ol><li>Run <code>make</code></li><li>Read <strong>all</strong> of <a href=\"https://x.org\">it</a></li></ol>\n<pre><code>ok\n</code></pre>"
            )
        );
    }

    #[test]
    fn markdown_text_drops_unsafe_links() {
        let output = clean(
            Input::Text("# Hi\n\n[bad](javascript:alert(1)) <img src=x onerror=y>".into()),
            &Options::default(),
        );
        assert_eq!(
            output.html.as_deref(),
            Some("<h1>Hi</h1>\n<p>bad &lt;img src=x onerror=y&gt;</p>")
        );
    }

    #[test]
    fn font_wraps_rich_output_from_markdown_text() {
        let options = Options {
            font: Some("Georgia".into()),
            font_size: Some(12.0),
            ..Options::default()
        };
        let output = clean(Input::Text("# Hi".into()), &options);
        assert_eq!(
            output.html.as_deref(),
            Some("<div style=\"font-family: 'Georgia'; font-size: 12pt\"><h1>Hi</h1></div>")
        );
    }

    #[test]
    fn rich_text_style_returns_html_and_text() {
        let output = clean(Input::Html("<p><b>Hi</b></p>".into()), &Options::default());
        assert_eq!(output.html.as_deref(), Some("<p><strong>Hi</strong></p>"));
        assert_eq!(output.text, "Hi");
    }

    #[test]
    fn plain_text_input_becomes_paragraphs_and_lists() {
        let output = clean(
            Input::Text("Shopping:\n• milk\n• eggs\n\nThanks,\nme".into()),
            &Options::default(),
        );
        assert_eq!(
            output.html.as_deref(),
            Some("<p>Shopping:</p>\n<ul><li>milk</li><li>eggs</li></ul>\n<p>Thanks, me</p>")
        );
        assert_eq!(output.text, "Shopping:\n\n- milk\n- eggs\n\nThanks, me");
    }

    #[test]
    fn plain_text_input_is_escaped() {
        let output = clean(Input::Text("<b>not bold</b>".into()), &Options::default());
        assert_eq!(
            output.html.as_deref(),
            Some("<p>&lt;b&gt;not bold&lt;/b&gt;</p>")
        );
    }
}
