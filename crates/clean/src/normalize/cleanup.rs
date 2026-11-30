use std::mem::take;

use crate::dom::{Element, Node};

const KEPT_EMPTY: &[&str] = &[
    "br", "img", "hr", "td", "th", "tr", "thead", "tbody", "tfoot",
];
const MERGEABLE: &[&str] = &["strong", "em", "u", "s", "code", "sub", "sup", "a"];
const SOLE_PARAGRAPH_HOSTS: &[&str] = &["li", "td", "th"];

/// Removes blocks without visible content and unwraps inline tags around blank text.
pub fn drop_empty(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        let Node::Element(mut element) = node else {
            out.push(node);
            continue;
        };
        element.children = drop_empty(take(&mut element.children));
        if KEPT_EMPTY.contains(&element.name.as_str()) || element.has_content() {
            out.push(Node::Element(element));
        } else if !crate::dom::is_block(&element.name) {
            out.extend(element.children);
        }
    }
    out
}

/// Joins neighbouring text nodes and identical inline tags, such as `<b>a</b><b>b</b>`.
pub fn merge_adjacent(nodes: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let rest = match out.last_mut() {
            Some(previous) => absorb(previous, node),
            None => Some(node),
        };
        out.extend(rest);
    }
    out.into_iter()
        .map(|node| match node {
            Node::Element(mut element) => {
                element.children = merge_adjacent(take(&mut element.children));
                Node::Element(element)
            }
            text => text,
        })
        .collect()
}

fn absorb(previous: &mut Node, node: Node) -> Option<Node> {
    match (previous, node) {
        (Node::Text(previous), Node::Text(text)) => {
            previous.push_str(&text);
            None
        }
        (Node::Element(previous), Node::Element(element)) if same_inline(previous, &element) => {
            previous.children.extend(element.children);
            None
        }
        (_, node) => Some(node),
    }
}

fn same_inline(a: &Element, b: &Element) -> bool {
    a.name == b.name && a.attrs == b.attrs && MERGEABLE.contains(&a.name.as_str())
}

/// `<li><p>text</p></li>` becomes `<li>text</li>`, also before a nested list; the same for table cells.
pub fn unwrap_sole_paragraphs(nodes: Vec<Node>) -> Vec<Node> {
    nodes.into_iter().map(unwrap_sole_paragraph).collect()
}

fn unwrap_sole_paragraph(node: Node) -> Node {
    let Node::Element(mut element) = node else {
        return node;
    };
    let mut children = unwrap_sole_paragraphs(take(&mut element.children));
    if SOLE_PARAGRAPH_HOSTS.contains(&element.name.as_str())
        && let Some((Node::Element(first), rest)) = children.split_first_mut()
        && first.name == "p"
        && (rest.is_empty() || element.name == "li" && rest.iter().all(is_list))
    {
        let inline = take(&mut first.children);
        children.splice(..1, inline);
    }
    element.children = children;
    Node::Element(element)
}

fn is_list(node: &Node) -> bool {
    node.is_named("ul") || node.is_named("ol")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn drops_empty_blocks_and_keeps_table_cells() {
        assert_eq!(
            drop_empty(parse::html(
                "<p> </p><p><br></p><h2></h2><ul><li></li></ul><table><tr><td></td><td>x</td></tr></table>"
            )),
            parse::html("<table><tr><td></td><td>x</td></tr></table>")
        );
    }

    #[test]
    fn unwraps_inline_tags_around_blank_text() {
        assert_eq!(
            merge_adjacent(drop_empty(parse::html(
                "<p>a<strong> </strong>b<em></em></p>"
            ))),
            parse::html("<p>a b</p>")
        );
    }

    #[test]
    fn keeps_images_as_content() {
        let html = "<p><a href=\"x\"><img src=\"i.png\"></a></p>";
        assert_eq!(drop_empty(parse::html(html)), parse::html(html));
    }

    #[test]
    fn merges_identical_neighbours() {
        assert_eq!(
            merge_adjacent(parse::html(
                "<p><strong>a</strong><strong>b</strong> <strong>c</strong></p>"
            )),
            parse::html("<p><strong>ab</strong> <strong>c</strong></p>")
        );
    }

    #[test]
    fn keeps_links_to_different_targets_apart() {
        let html = "<p><a href=\"1\">a</a><a href=\"2\">b</a></p>";
        assert_eq!(merge_adjacent(parse::html(html)), parse::html(html));
    }

    #[test]
    fn merges_formatting_nested_in_merged_tags() {
        assert_eq!(
            merge_adjacent(parse::html(
                "<p><strong><em>a</em></strong><strong><em>b</em></strong></p>"
            )),
            parse::html("<p><strong><em>ab</em></strong></p>")
        );
    }

    #[test]
    fn unwraps_a_single_paragraph_in_list_items_and_cells() {
        assert_eq!(
            unwrap_sole_paragraphs(parse::html(
                "<ul><li><p>a</p></li><li><p>b</p><p>c</p></li></ul>"
            )),
            parse::html("<ul><li>a</li><li><p>b</p><p>c</p></li></ul>")
        );
    }

    #[test]
    fn unwraps_the_paragraph_before_a_nested_list() {
        assert_eq!(
            unwrap_sole_paragraphs(parse::html(
                "<ul><li><p>a</p><ul><li><p>b</p></li></ul></li><li><p>c</p><p>d</p><ol><li>e</li></ol></li></ul>"
            )),
            parse::html(
                "<ul><li>a<ul><li>b</li></ul></li><li><p>c</p><p>d</p><ol><li>e</li></ol></li></ul>"
            )
        );
    }
}
