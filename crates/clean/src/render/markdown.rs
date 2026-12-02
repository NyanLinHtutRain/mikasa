use htmd::HtmlToMarkdown;
use htmd::options::{BulletListMarker, HrStyle, Options};

use super::{fragment, text};
use crate::dom::Node;
use crate::markdown::fix_tables;

/// Markdown with ATX headings, `-` bullets and fenced code; falls back to plain text on failure.
pub fn markdown(nodes: &[Node]) -> String {
    let converter = HtmlToMarkdown::builder()
        .options(Options {
            bullet_list_marker: BulletListMarker::Dash,
            hr_style: HrStyle::Dashes,
            ul_bullet_spacing: 1,
            ol_number_spacing: 1,
            ..Options::default()
        })
        .build();
    converter
        .convert(fragment(nodes).as_str())
        .map(|markdown| fix_tables(markdown.trim()))
        .unwrap_or_else(|_| text(nodes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn converted(html: &str) -> String {
        markdown(&parse::html(html))
    }

    #[test]
    fn writes_headings_emphasis_links_and_lists() {
        assert_eq!(
            converted(
                "<h2>Plan</h2><p><strong>Bold</strong>, <em>it</em> and <a href=\"https://x.org\">link</a></p><ul><li>a</li><li>b</li></ul><ol><li>one</li></ol>"
            ),
            "## Plan\n\n**Bold**, *it* and [link](https://x.org)\n\n- a\n- b\n\n1. one"
        );
    }

    #[test]
    fn writes_fenced_code_quotes_and_tables() {
        assert_eq!(
            converted(
                "<pre><code>let x = 1;\n</code></pre><blockquote><p>q</p></blockquote><table><tr><th>h</th></tr><tr><td>1</td></tr></table>"
            ),
            "```\nlet x = 1;\n```\n\n> q\n\n| h   |\n| --- |\n| 1   |"
        );
    }
}
