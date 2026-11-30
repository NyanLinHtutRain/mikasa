use std::collections::{HashMap, HashSet};

use ammonia::Builder;

use crate::dom::DIV_LIKE;

const TAGS: &[&str] = &[
    "p",
    "br",
    "hr",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "pre",
    "code",
    "ul",
    "ol",
    "li",
    "table",
    "caption",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "a",
    "img",
    "strong",
    "b",
    "em",
    "i",
    "u",
    "s",
    "strike",
    "del",
    "sub",
    "sup",
    "div",
    "span",
];

const DROPPED_WITH_CONTENT: &[&str] = &[
    "script", "style", "title", "template", "noscript", "iframe", "object", "embed", "canvas",
    "svg", "math",
];

const URL_SCHEMES: &[&str] = &["http", "https", "mailto", "tel"];

/// Applies the allowlist: structural tags only, and no attributes beyond links, images and cell spans.
pub fn html(source: &str) -> String {
    let cell = HashSet::from(["colspan", "rowspan"]);
    let attributes = HashMap::from([
        ("a", HashSet::from(["href"])),
        ("img", HashSet::from(["src", "alt"])),
        ("td", cell.clone()),
        ("th", cell),
    ]);
    Builder::empty()
        .tags(TAGS.iter().chain(DIV_LIKE).copied().collect())
        .clean_content_tags(DROPPED_WITH_CONTENT.iter().copied().collect())
        .tag_attributes(attributes)
        .generic_attributes(HashSet::new())
        .url_schemes(URL_SCHEMES.iter().copied().collect())
        .link_rel(None)
        .strip_comments(true)
        .clean(source)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_styles_classes_and_ids() {
        let clean = html(
            "<p class=\"x\" id=\"y\" style=\"color:red;background:#000\"><font color=\"red\">hi</font></p>",
        );
        assert_eq!(clean, "<p>hi</p>");
    }

    #[test]
    fn drops_scripts_and_styles_with_their_content() {
        let clean = html("<style>p{}</style><script>x()</script><title>T</title><p>ok</p>");
        assert_eq!(clean, "<p>ok</p>");
    }

    #[test]
    fn keeps_only_allowed_attributes() {
        let clean = html(
            "<a href=\"https://a.b\" target=\"_blank\">l</a><img src=\"https://a.b/i.png\" alt=\"i\" width=\"9\">",
        );
        assert_eq!(
            clean,
            "<a href=\"https://a.b\">l</a><img src=\"https://a.b/i.png\" alt=\"i\">"
        );
    }

    #[test]
    fn removes_unsafe_links() {
        assert_eq!(html("<a href=\"javascript:alert(1)\">x</a>"), "<a>x</a>");
    }

    #[test]
    fn keeps_structural_containers_for_their_block_boundary() {
        assert_eq!(
            html("<dl><dt>Term</dt><dd>Def</dd></dl>"),
            "<dl><dt>Term</dt><dd>Def</dd></dl>"
        );
    }
}
