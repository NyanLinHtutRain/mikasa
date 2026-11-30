use std::mem::take;

use crate::dom::Node;

const TRIMMED: &[&str] = &[
    "p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "td", "th", "caption",
];

/// Drops line breaks at the edges of blocks and splits paragraphs at blank lines (`<br><br>`).
pub fn fix(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        let Node::Element(mut element) = node else {
            out.push(node);
            continue;
        };
        element.children = fix(take(&mut element.children));
        if TRIMMED.contains(&element.name.as_str()) {
            trim(&mut element.children);
        }
        if element.name == "p" {
            out.extend(split(element.children));
        } else {
            out.push(Node::Element(element));
        }
    }
    out
}

fn is_blank_or_break(node: &Node) -> bool {
    match node {
        Node::Text(text) => text.trim().is_empty(),
        node => node.is_named("br"),
    }
}

fn trim(children: &mut Vec<Node>) {
    let start = children
        .iter()
        .position(|node| !is_blank_or_break(node))
        .unwrap_or(children.len());
    let end = children
        .iter()
        .rposition(|node| !is_blank_or_break(node))
        .map_or(start, |last| last + 1);
    children.truncate(end);
    children.drain(..start);
}

fn split(children: Vec<Node>) -> Vec<Node> {
    let mut parts = vec![Vec::new()];
    let mut pending = Vec::new();
    let mut breaks = 0;
    for node in children {
        if is_blank_or_break(&node) {
            breaks += usize::from(node.is_named("br"));
            pending.push(node);
            continue;
        }
        if breaks >= 2 {
            parts.push(Vec::new());
            pending.clear();
        }
        breaks = 0;
        if let Some(part) = parts.last_mut() {
            part.append(&mut pending);
            part.push(node);
        }
    }
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| Node::element("p", part))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn trims_breaks_at_block_edges() {
        assert_eq!(
            fix(parse::html("<p><br>a<br>b<br></p><li><br>c</li>")),
            parse::html("<p>a<br>b</p><li>c</li>")
        );
    }

    #[test]
    fn splits_paragraphs_at_double_breaks() {
        assert_eq!(
            fix(parse::html("<p>one<br> <br>two<br>three</p>")),
            parse::html("<p>one</p><p>two<br>three</p>")
        );
    }
}
