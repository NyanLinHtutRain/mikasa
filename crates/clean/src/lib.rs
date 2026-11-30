//! Clean Paste: turns messy clipboard HTML or text into clean structure. Pure, no I/O.

mod dom;
mod normalize;
mod parse;
mod render;
mod sanitize;
mod source;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Html(String),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    RichText,
    PlainText,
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
}

pub fn clean(input: Input, options: &Options) -> Output {
    let nodes = match input {
        Input::Html(html) => parse::html(&sanitize::html(&source::fix(&html))),
        Input::Text(text) => parse::text(&text),
    };
    let nodes = normalize::run(nodes);
    let html = (options.style == Style::RichText).then(|| render::html(&nodes, options));
    Output {
        html,
        text: render::text(&nodes),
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
        assert_eq!(output.text, "Hi");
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
