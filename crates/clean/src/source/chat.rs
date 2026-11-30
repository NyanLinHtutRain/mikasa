use std::mem::take;

use super::{has_class, text_of};
use crate::dom::{Element, Node};

/// ChatGPT, Claude, Gemini and Copilot answer markup.
pub const MARKERS: &[&str] = &[
    "data-message-author-role",
    "data-start=",
    "bg-token-",
    "text-token-",
    "font-claude-",
    "standard-markdown",
    "code-block__code",
    "markdown-main-panel",
    "model-response-text",
    "data-path-to-node",
    "data-content=\"ai-message\"",
];

const TOOLBAR_TEXT_LIMIT: usize = 60;
const LABEL_TEXT_LIMIT: usize = 20;
const CONTENT: &[&str] = &[
    "pre",
    "code",
    "p",
    "li",
    "table",
    "blockquote",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
];

/// Removes chat UI: copy buttons, toolbars, code language labels, screen-reader labels.
pub fn fix(nodes: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let Node::Element(element) = node else {
            out.push(node);
            continue;
        };
        let Some(node) = fix_element(element) else {
            continue;
        };
        if node.is_named("pre") {
            drop_language_label(&mut out);
        }
        out.push(node);
    }
    out
}

// A styled one-word `div` right before a code block is its language label; chat prose is never a classed `div`.
fn drop_language_label(out: &mut Vec<Node>) {
    let Some(index) = out
        .iter()
        .rposition(|node| !matches!(node, Node::Text(text) if text.trim().is_empty()))
    else {
        return;
    };
    let Node::Element(element) = &out[index] else {
        return;
    };
    let mut text = String::new();
    text_of(&element.children, &mut text);
    let text = text.trim();
    let is_label = element.name == "div"
        && element.attr("class").is_some()
        && !contains(&element.children, CONTENT)
        && !text.is_empty()
        && text.chars().count() <= LABEL_TEXT_LIMIT
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || "+#._-".contains(c));
    if is_label {
        out.remove(index);
    }
}

fn fix_element(mut element: Element) -> Option<Node> {
    if element.name == "button" || has_class(&element, "sr-only") || is_toolbar(&element) {
        return None;
    }
    element.children = fix(take(&mut element.children));
    if element.name == "pre" {
        let mut code = Vec::new();
        collect_code(&element.children, &mut code);
        if !code.is_empty() {
            element.children = code;
        }
    }
    Some(Node::Element(element))
}

fn is_toolbar(element: &Element) -> bool {
    if !contains(&element.children, &["button"]) || contains(&element.children, CONTENT) {
        return false;
    }
    let mut text = String::new();
    text_of(&element.children, &mut text);
    text.trim().chars().count() <= TOOLBAR_TEXT_LIMIT
}

fn contains(nodes: &[Node], names: &[&str]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Element(element) => {
            names.contains(&element.name.as_str()) || contains(&element.children, names)
        }
        Node::Text(_) => false,
    })
}

fn collect_code(nodes: &[Node], out: &mut Vec<Node>) {
    for node in nodes {
        if let Node::Element(element) = node {
            if element.name == "code" {
                out.push(node.clone());
            } else {
                collect_code(&element.children, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, render};

    fn fixed(html: &str) -> String {
        render::fragment(&fix(parse::html(html)))
    }

    #[test]
    fn keeps_only_the_code_inside_a_code_block() {
        assert_eq!(
            fixed(
                "<pre><div><div>python</div><div><button>Copy</button></div><div><code>x = 1</code></div></div></pre>"
            ),
            "<pre><code>x = 1</code></pre>"
        );
    }

    #[test]
    fn removes_toolbars_buttons_and_screen_reader_labels() {
        assert_eq!(
            fixed(
                r#"<h6 class="sr-only">ChatGPT said:</h6><div><span>Python</span><div><button><span>content_copy</span></button></div></div><pre><code>x</code></pre>"#
            ),
            "<pre><code>x</code></pre>"
        );
    }

    #[test]
    fn removes_a_language_label_before_a_code_block() {
        assert_eq!(
            fixed(
                "<div class=\"label\">bash</div>\n<pre><code>ls</code></pre><div>Output here</div><pre><code>a</code></pre>"
            ),
            "\n<pre><code>ls</code></pre><div>Output here</div><pre><code>a</code></pre>"
        );
    }

    #[test]
    fn keeps_a_one_word_line_of_content_before_a_code_block() {
        let html = "<div>Output</div><pre><code>a</code></pre><div class=\"x\">Output:</div><pre><code>b</code></pre>";
        assert_eq!(fixed(html), html);
    }

    #[test]
    fn keeps_content_that_sits_next_to_a_button() {
        let html = "<div><p>Answer text</p><button>Retry</button></div>";
        assert_eq!(fixed(html), "<div><p>Answer text</p></div>");
    }
}
