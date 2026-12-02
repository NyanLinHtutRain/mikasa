use super::footnotes;
use crate::libreoffice::escape;
use mikasa_clean::{Input, Options, Style};
use std::path::Path;

/// Cleans Markdown source into Markdown, keeping its footnotes.
pub(super) fn markdown(source: &str) -> String {
    let (body, notes) = footnotes::split(source);
    format!(
        "{}\n",
        notes.restore(&clean_markdown(&body), clean_markdown)
    )
}

fn clean_markdown(source: &str) -> String {
    let options = Options {
        style: Style::Markdown,
        ..Options::default()
    };
    let output = mikasa_clean::clean(Input::Markdown(source.into()), &options);
    output.markdown.unwrap_or(output.text)
}

/// Cleans an HTML document into a standalone one titled after `path`.
pub(super) fn html(source: &str, path: &Path) -> String {
    let title = path.file_stem().unwrap_or_default().to_string_lossy();
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n</head>\n<body>\n{}\n</body>\n</html>\n",
        escape(&title),
        fragment(source)
    )
}

/// Cleans HTML into a clean HTML fragment without a font.
pub(super) fn fragment(source: &str) -> String {
    let output = mikasa_clean::clean(Input::Html(source.into()), &Options::default());
    output.html.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_keeps_structure_and_drops_noise() {
        let source = "# Title\n\n\n\nSome  **bold**\u{200b} text.\n\n* one\n* two\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n![dot](dot.png)\n";
        assert_eq!(
            markdown(source),
            "# Title\n\nSome **bold** text.\n\n- one\n- two\n\n| A   | B   |\n| --- | --- |\n| 1   | 2   |\n\n![dot](dot.png)\n"
        );
    }

    #[test]
    fn markdown_keeps_footnotes() {
        let source = "Text  with a note.[^1]\n\n[^1]: The **note**\u{200b} text.\n";
        assert_eq!(
            markdown(source),
            "Text with a note.[^1]\n\n[^1]: The **note** text.\n"
        );
    }

    #[test]
    fn markdown_keeps_single_star_emphasis() {
        assert_eq!(
            markdown("Some *italic* text.\n\n- a\n- b\n"),
            "Some *italic* text.\n\n- a\n- b\n"
        );
    }

    #[test]
    fn markdown_keeps_indented_code() {
        assert_eq!(
            markdown("Notes\n\n    let x = 1;\n    let y = 2;\n"),
            "Notes\n\n```\nlet x = 1;\nlet y = 2;\n```\n"
        );
    }

    #[test]
    fn markdown_keeps_emphasis_in_footnotes() {
        assert_eq!(
            markdown("Text.[^1]\n\n[^1]: See *Ref*, p. 2.\n"),
            "Text.[^1]\n\n[^1]: See *Ref*, p. 2.\n"
        );
    }

    #[test]
    fn html_becomes_a_clean_standalone_page() {
        let source = "<html><head><title>Old</title><style>p{}</style></head><body><h1 style=\"color:red\">Hi</h1><p><span style=\"font-family:Papyrus\">a&nbsp;&nbsp;b</span></p><p></p><img src=\"dot.png\" alt=\"dot\"></body></html>";
        assert_eq!(
            html(source, Path::new("/docs/a & b.html")),
            "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>a &amp; b</title>\n</head>\n<body>\n<h1>Hi</h1>\n<p>a b</p>\n<p><img src=\"dot.png\" alt=\"dot\"></p>\n</body>\n</html>\n"
        );
    }
}
