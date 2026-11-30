use std::mem::take;

use crate::dom::{DIV_LIKE, Element, Node};

const FORMATTING: &[&str] = &["strong", "em", "u", "s", "code", "sub", "sup"];

enum Action {
    Keep,
    Unwrap,
    Remove,
    Rename(&'static str),
    Distribute,
}

/// Maps tags to one name each, then unwraps tags that carry no meaning.
pub fn simplify(nodes: Vec<Node>) -> Vec<Node> {
    simplify_in(nodes, &mut Vec::new())
}

fn simplify_in(nodes: Vec<Node>, open: &mut Vec<String>) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        let Node::Element(mut element) = node else {
            out.push(node);
            continue;
        };
        if let Some(name) = canonical(&element.name) {
            element.name = name.to_owned();
        }
        open.push(element.name.clone());
        element.children = simplify_in(take(&mut element.children), open);
        open.pop();
        match action(&element, open) {
            Action::Keep => out.push(Node::Element(element)),
            Action::Unwrap => out.extend(element.children),
            Action::Remove => {}
            Action::Distribute => out.extend(distribute_link(element)),
            Action::Rename(name) => {
                element.name = name.to_owned();
                out.push(Node::Element(element));
            }
        }
    }
    out
}

fn canonical(name: &str) -> Option<&'static str> {
    match name {
        "b" => Some("strong"),
        "i" => Some("em"),
        "strike" | "del" => Some("s"),
        name if DIV_LIKE.contains(&name) => Some("div"),
        _ => None,
    }
}

fn action(element: &Element, open: &[String]) -> Action {
    let name = element.name.as_str();
    let has_block = element.children.iter().any(Node::is_block);
    match name {
        "span" => Action::Unwrap,
        "a" if element.attr("href").is_none() => Action::Unwrap,
        "img" if element.attr("src").is_none_or(str::is_empty) => Action::Remove,
        "div" if has_block => Action::Unwrap,
        "div" => Action::Rename("p"),
        "a" if has_block => Action::Distribute,
        _ if FORMATTING.contains(&name) && open.iter().any(|tag| tag == name) => Action::Unwrap,
        _ if has_block && !crate::dom::is_block(name) => Action::Unwrap,
        _ => Action::Keep,
    }
}

// A link around blocks moves into each block's inline content so the target survives.
fn distribute_link(link: Element) -> Vec<Node> {
    let mut out = Vec::new();
    let mut run = Vec::new();
    for child in link.children {
        if !child.is_block() {
            run.push(child);
            continue;
        }
        wrap_run(&link.attrs, &mut run, &mut out);
        out.push(link_inside(&link.attrs, child));
    }
    wrap_run(&link.attrs, &mut run, &mut out);
    out
}
fn link_inside(attrs: &[(String, String)], node: Node) -> Node {
    let Node::Element(mut block) = node else {
        return node;
    };
    if block.children.iter().any(Node::is_block) {
        block.children = take(&mut block.children)
            .into_iter()
            .map(|child| link_inside(attrs, child))
            .collect();
    } else if block.has_content() && !block.children.is_empty() {
        block.children = vec![link(attrs, take(&mut block.children))];
    }
    Node::Element(block)
}
fn wrap_run(attrs: &[(String, String)], run: &mut Vec<Node>, out: &mut Vec<Node>) {
    if run.iter().any(Node::has_content) {
        out.push(link(attrs, take(run)));
    } else {
        out.append(run);
    }
}
fn link(attrs: &[(String, String)], children: Vec<Node>) -> Node {
    Node::Element(Element {
        name: "a".to_owned(),
        attrs: attrs.to_vec(),
        children,
    })
}
/// Wraps inline runs that sit next to blocks at the top level or in a quote into paragraphs.
pub fn wrap_loose_inline(nodes: Vec<Node>) -> Vec<Node> {
    group(nodes.into_iter().map(wrap_in_children).collect())
}

fn wrap_in_children(node: Node) -> Node {
    let Node::Element(mut element) = node else {
        return node;
    };
    let children: Vec<Node> = take(&mut element.children)
        .into_iter()
        .map(wrap_in_children)
        .collect();
    let mixed = element.name == "blockquote" && children.iter().any(Node::is_block);
    element.children = if mixed { group(children) } else { children };
    Node::Element(element)
}

fn group(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::new();
    let mut run = Vec::new();
    for node in nodes {
        if node.is_block() {
            flush_run(&mut run, &mut out);
            out.push(node);
        } else {
            run.push(node);
        }
    }
    flush_run(&mut run, &mut out);
    out
}

fn flush_run(run: &mut Vec<Node>, out: &mut Vec<Node>) {
    if run.iter().any(Node::has_content) {
        out.push(Node::element("p", take(run)));
    }
    run.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::normalize::cleanup::merge_adjacent;
    use crate::parse;

    fn simplified(html: &str) -> Vec<Node> {
        merge_adjacent(wrap_loose_inline(simplify(parse::html(html))))
    }

    #[test]
    fn maps_legacy_tags_to_one_name() {
        assert_eq!(
            simplified("<p><b>a</b><i>b</i><strike>c</strike><del>d</del></p>"),
            parse::html("<p><strong>a</strong><em>b</em><s>cd</s></p>")
        );
    }

    #[test]
    fn unwraps_spans_and_links_without_targets() {
        assert_eq!(
            simplified("<p><span>a</span><a>b</a></p>"),
            parse::html("<p>ab</p>")
        );
    }

    #[test]
    fn turns_inline_divs_into_paragraphs_and_unwraps_the_rest() {
        assert_eq!(
            simplified("<div><div>one</div><div><div>two</div></div></div>"),
            parse::html("<p>one</p><p>two</p>")
        );
    }

    #[test]
    fn unwraps_formatting_nested_in_itself() {
        assert_eq!(
            simplified("<p><strong>a<b>b</b></strong></p>"),
            parse::html("<p><strong>ab</strong></p>")
        );
    }

    #[test]
    fn unwraps_inline_tags_that_hold_blocks() {
        assert_eq!(
            simplified("<strong><div>a</div><div>b</div></strong>"),
            parse::html("<p>a</p><p>b</p>")
        );
    }

    #[test]
    fn keeps_links_that_wrap_blocks() {
        assert_eq!(
            simplified(r#"<a href="https://x.com"><div>Title</div><div>Sub</div></a>"#),
            parse::html(
                r#"<p><a href="https://x.com">Title</a></p><p><a href="https://x.com">Sub</a></p>"#
            )
        );
    }
    #[test]
    fn wraps_loose_text_between_blocks() {
        assert_eq!(
            simplified("lead<p>body</p>tail <em>end</em>"),
            parse::html("<p>lead</p><p>body</p><p>tail <em>end</em></p>")
        );
    }

    #[test]
    fn keeps_text_before_a_nested_list_in_the_item() {
        assert_eq!(
            simplified("<ul><li>a<ul><li>b</li></ul></li></ul>"),
            parse::html("<ul><li>a<ul><li>b</li></ul></li></ul>")
        );
    }
}
