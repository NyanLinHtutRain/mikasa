use std::mem::take;

use super::has_class;
use crate::dom::{Element, Node};

/// Notion block classes on lists and pages.
pub const MARKERS: &[&str] = &[
    "class=\"bulleted-list\"",
    "class=\"numbered-list\"",
    "class=\"to-do-list\"",
    "notion-",
];

/// Joins the one-item lists Notion writes per bullet and keeps to-do check marks as text.
pub fn fix(nodes: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let node = match node {
            Node::Element(element) => check_mark(element),
            text => text,
        };
        if let Node::Element(list) = &node
            && is_list(list)
            && let Some(previous) = previous_list(&mut out, &list.name)
        {
            if let Node::Element(list) = node {
                previous.children.extend(list.children);
            }
            continue;
        }
        out.push(node);
    }
    out
}

fn check_mark(mut element: Element) -> Node {
    if has_class(&element, "checkbox") {
        let mark = if has_class(&element, "checkbox-on") {
            "☑"
        } else {
            "☐"
        };
        return Node::Text(format!("{mark} "));
    }
    element.children = fix(take(&mut element.children));
    Node::Element(element)
}

fn is_list(element: &Element) -> bool {
    matches!(element.name.as_str(), "ul" | "ol")
}

fn previous_list<'a>(out: &'a mut Vec<Node>, name: &str) -> Option<&'a mut Element> {
    while matches!(out.last(), Some(Node::Text(text)) if text.trim().is_empty()) {
        out.pop();
    }
    match out.last_mut() {
        Some(Node::Element(previous)) if previous.name == name => Some(previous),
        _ => None,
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
    fn joins_neighbouring_lists_of_the_same_kind() {
        assert_eq!(
            fixed(
                "<ul><li>a</li></ul>\n<ul><li>b</li></ul><ol><li>c</li></ol><p>x</p><ol><li>d</li></ol>"
            ),
            "<ul><li>a</li><li>b</li></ul><ol><li>c</li></ol><p>x</p><ol><li>d</li></ol>"
        );
    }

    #[test]
    fn keeps_to_do_check_marks_as_text() {
        assert_eq!(
            fixed(
                r#"<li><div class="checkbox checkbox-on"></div> Done</li><li><div class="checkbox checkbox-off"></div> Open</li>"#
            ),
            "<li>☑  Done</li><li>☐  Open</li>"
        );
    }
}
