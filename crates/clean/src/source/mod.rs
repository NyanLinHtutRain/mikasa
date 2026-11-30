mod chat;
mod docs;
mod notion;
mod styles;
mod word;

use std::borrow::Cow;

use crate::dom::{Element, Node};
use crate::{parse, render};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Chat,
    Word,
    GoogleDocs,
    Notion,
}

/// Rewrites HTML from a known source before sanitizing; any other HTML is returned untouched.
pub fn fix(html: &str) -> Cow<'_, str> {
    let Some(source) = detect(html) else {
        return Cow::Borrowed(html);
    };
    let nodes = parse::html(html);
    let nodes = match source {
        Source::Chat => chat::fix(nodes),
        Source::Word => styles::to_tags(word::fix(nodes)),
        Source::GoogleDocs => styles::to_tags(docs::fix(nodes)),
        Source::Notion => notion::fix(nodes),
    };
    Cow::Owned(render::fragment(&nodes))
}

fn detect(html: &str) -> Option<Source> {
    let has = |markers: &[&str]| markers.iter().any(|marker| html.contains(marker));
    if has(docs::MARKERS) {
        Some(Source::GoogleDocs)
    } else if has(word::MARKERS) {
        Some(Source::Word)
    } else if has(notion::MARKERS) {
        Some(Source::Notion)
    } else if has(chat::MARKERS) {
        Some(Source::Chat)
    } else {
        None
    }
}

// The lowercase value of one CSS property in the element's `style` attribute.
fn style(element: &Element, property: &str) -> Option<String> {
    element.attr("style")?.split(';').find_map(|declaration| {
        let (name, value) = declaration.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case(property)
            .then(|| value.trim().to_ascii_lowercase())
    })
}

fn has_class(element: &Element, class: &str) -> bool {
    element
        .attr("class")
        .is_some_and(|classes| classes.split_whitespace().any(|name| name == class))
}

fn text_of(nodes: &[Node], out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(text),
            Node::Element(element) => text_of(&element.children, out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_each_source_family() {
        let cases = [
            (
                r#"<b style="font-weight:normal;" id="docs-internal-guid-1a"><p>x</p></b>"#,
                Source::GoogleDocs,
            ),
            ("<p class=MsoNormal>x<o:p></o:p></p>", Source::Word),
            (
                r#"<ul class="bulleted-list"><li>x</li></ul>"#,
                Source::Notion,
            ),
            (
                r#"<div data-message-author-role="assistant"><p>x</p></div>"#,
                Source::Chat,
            ),
            (
                r#"<div class="font-claude-response"><p>x</p></div>"#,
                Source::Chat,
            ),
            (
                r#"<div class="markdown markdown-main-panel"><p>x</p></div>"#,
                Source::Chat,
            ),
            (
                r#"<div data-content="ai-message"><p>x</p></div>"#,
                Source::Chat,
            ),
        ];
        for (html, source) in cases {
            assert_eq!(detect(html), Some(source), "{html}");
        }
    }

    #[test]
    fn leaves_html_from_unknown_sources_untouched() {
        let html =
            r#"<div class="markdown-body"><pre><code>x</code><button>Copy</button></pre></div>"#;
        assert!(matches!(fix(html), Cow::Borrowed(same) if same == html));
    }

    #[test]
    fn ignores_the_word_notion_in_ordinary_pages() {
        let html = r#"<p>See <a href="https://github.com/makenotion/notion-sdk-js">notion-sdk-js</a></p><ul><li>a</li></ul><ul><li>b</li></ul>"#;
        assert_eq!(detect(html), None);
    }

    #[test]
    fn reads_one_style_property() {
        let Node::Element(span) =
            &parse::html(r#"<span style="Font-Weight : 700;color:red">x</span>"#)[0]
        else {
            panic!("expected an element");
        };
        assert_eq!(style(span, "font-weight").as_deref(), Some("700"));
        assert_eq!(style(span, "font-style"), None);
    }
}
