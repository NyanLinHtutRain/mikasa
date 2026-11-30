use html5ever::driver::{ParseOpts, parse_fragment};
use html5ever::tendril::TendrilSink;
use html5ever::{QualName, local_name, ns};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

use crate::dom::{Element, Node};
use crate::normalize::starts_with_bullet;

/// Deeper subtrees are flattened to their text so later recursive passes stay within the stack.
const MAX_DEPTH: usize = 200;

pub fn html(source: &str) -> Vec<Node> {
    let context = QualName::new(None, ns!(html), local_name!("div"));
    let dom = parse_fragment(
        RcDom::default(),
        ParseOpts::default(),
        context,
        vec![],
        false,
    )
    .one(source);
    let root = dom.document.children.borrow().first().cloned();
    root.map(|root| children(&root, 0)).unwrap_or_default()
}

/// Plain text becomes paragraphs: blank lines split them, other line breaks are joined.
pub fn text(source: &str) -> Vec<Node> {
    let mut paragraphs = Vec::new();
    let mut current = String::new();
    for line in source.lines().map(str::trim) {
        if line.is_empty() || starts_with_bullet(line) {
            flush(&mut current, &mut paragraphs);
        }
        if !line.is_empty() {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(line);
        }
    }
    flush(&mut current, &mut paragraphs);
    paragraphs
}

fn flush(current: &mut String, paragraphs: &mut Vec<Node>) {
    if !current.is_empty() {
        paragraphs.push(Node::element(
            "p",
            vec![Node::Text(std::mem::take(current))],
        ));
    }
}

fn children(handle: &Handle, depth: usize) -> Vec<Node> {
    handle
        .children
        .borrow()
        .iter()
        .filter_map(|child| convert(child, depth + 1))
        .collect()
}

fn convert(handle: &Handle, depth: usize) -> Option<Node> {
    match &handle.data {
        NodeData::Text { contents } => Some(Node::Text(contents.borrow().to_string())),
        NodeData::Element { .. } if depth > MAX_DEPTH => Some(Node::Text(flat_text(handle))),
        NodeData::Element { name, attrs, .. } => Some(Node::Element(Element {
            name: name.local.to_string(),
            attrs: attrs
                .borrow()
                .iter()
                .map(|attr| (attr.name.local.to_string(), attr.value.to_string()))
                .collect(),
            children: children(handle, depth),
        })),
        _ => None,
    }
}

fn flat_text(handle: &Handle) -> String {
    let mut text = String::new();
    let mut stack = vec![handle.clone()];
    while let Some(node) = stack.pop() {
        if let NodeData::Text { contents } = &node.data {
            text.push_str(&contents.borrow());
        }
        stack.extend(node.children.borrow().iter().rev().cloned());
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(text: &str) -> Node {
        Node::element("p", vec![Node::Text(text.into())])
    }

    #[test]
    fn html_keeps_elements_attributes_and_text() {
        let nodes = html("<p>a <a href=\"x\">b</a></p>");
        let Node::Element(p) = &nodes[0] else {
            panic!("expected an element");
        };
        assert_eq!(p.name, "p");
        let Node::Element(link) = &p.children[1] else {
            panic!("expected a link");
        };
        assert_eq!(link.attr("href"), Some("x"));
    }

    #[test]
    fn deep_nesting_is_flattened_to_text() {
        let source = format!("{}deep{}", "<div>".repeat(5000), "</div>".repeat(5000));
        let nodes = html(&source);
        let mut node = &nodes[0];
        let mut depth = 0;
        while let Node::Element(element) = node {
            node = &element.children[0];
            depth += 1;
        }
        assert!(depth <= MAX_DEPTH + 1);
        assert_eq!(node, &Node::Text("deep".into()));
    }

    #[test]
    fn text_splits_on_blank_lines_and_joins_wrapped_lines() {
        let nodes = text("First line\nwrapped here.\r\n\r\nSecond.\n");
        assert_eq!(
            nodes,
            vec![paragraph("First line wrapped here."), paragraph("Second.")]
        );
    }

    #[test]
    fn text_starts_a_paragraph_at_each_bullet_line() {
        let nodes = text("Items:\n• one\n• two\ncontinued");
        assert_eq!(
            nodes,
            vec![
                paragraph("Items:"),
                paragraph("• one"),
                paragraph("• two continued")
            ]
        );
    }
}
