use std::mem::take;

use crate::dom::{Element, Node};

/// Google Docs, Sheets and Slides wrap every copy in a `docs-internal-guid` element.
pub const MARKERS: &[&str] = &["id=\"docs-internal-guid-"];

const LISTS: &[&str] = &["ul", "ol"];

/// Unwraps the `<b style="font-weight:normal">` copy wrapper and moves nested lists into their item.
pub fn fix(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        let Node::Element(mut element) = node else {
            out.push(node);
            continue;
        };
        element.children = fix(take(&mut element.children));
        if is_wrapper(&element) {
            out.extend(element.children);
            continue;
        }
        if LISTS.contains(&element.name.as_str()) {
            element.children = nest_lists(take(&mut element.children));
        }
        out.push(Node::Element(element));
    }
    out
}

fn is_wrapper(element: &Element) -> bool {
    element
        .attr("id")
        .is_some_and(|id| id.starts_with("docs-internal-guid-"))
}

fn nest_lists(children: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(children.len());
    for child in children {
        let is_list = matches!(&child, Node::Element(list) if LISTS.contains(&list.name.as_str()));
        let previous_item = out
            .iter_mut()
            .rev()
            .find(|node| !matches!(node, Node::Text(text) if text.trim().is_empty()));
        match previous_item {
            Some(Node::Element(item)) if is_list && item.name == "li" => item.children.push(child),
            _ => out.push(child),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, render};

    fn fixed(html: &str) -> String {
        render::fragment(&fix(parse::html(html)))
    }

    #[test]
    fn unwraps_the_copy_wrapper() {
        assert_eq!(
            fixed(
                r#"<b style="font-weight:normal;" id="docs-internal-guid-1a2b"><span>plain</span></b>"#
            ),
            "<span>plain</span>"
        );
    }

    #[test]
    fn moves_a_list_nested_in_a_list_into_the_previous_item() {
        assert_eq!(
            fixed("<ul><li>a</li> <ul><li>b</li></ul><li>c</li></ul>"),
            "<ul><li>a<ul><li>b</li></ul></li> <li>c</li></ul>"
        );
    }
}
