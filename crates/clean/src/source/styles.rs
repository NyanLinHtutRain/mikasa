use std::mem::take;

use super::style;
use crate::dom::{Element, Node};

const MONOSPACE: &[&str] = &[
    "mono",
    "monospace",
    "courier",
    "consolas",
    "menlo",
    "monaco",
];

#[derive(Clone, Copy, Default)]
struct Context {
    heading: bool,
    link: bool,
    pre: bool,
}

/// Turns formatting that a source only expresses in `span` styles into tags, since sanitizing drops styles.
pub fn to_tags(nodes: Vec<Node>) -> Vec<Node> {
    walk(nodes, Context::default())
}

fn walk(nodes: Vec<Node>, context: Context) -> Vec<Node> {
    nodes
        .into_iter()
        .map(|node| match node {
            Node::Element(element) => convert(element, context),
            text => text,
        })
        .collect()
}

fn convert(mut element: Element, mut context: Context) -> Node {
    let name = element.name.as_str();
    context.heading |= matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
    context.link |= name == "a";
    context.pre |= name == "pre";
    let tags = if name == "span" {
        tags(&element, context)
    } else {
        Vec::new()
    };
    element.children = walk(take(&mut element.children), context);
    let mut node = Node::Element(element);
    for tag in tags.into_iter().rev() {
        node = Node::element(tag, vec![node]);
    }
    node
}

fn tags(span: &Element, context: Context) -> Vec<&'static str> {
    let mut tags = Vec::new();
    if !context.heading && style(span, "font-weight").is_some_and(|weight| is_bold(&weight)) {
        tags.push("strong");
    }
    if style(span, "font-style").is_some_and(|value| value == "italic" || value == "oblique") {
        tags.push("em");
    }
    let decoration = style(span, "text-decoration")
        .or_else(|| style(span, "text-decoration-line"))
        .unwrap_or_default();
    if !context.link && decoration.contains("underline") {
        tags.push("u");
    }
    if decoration.contains("line-through") {
        tags.push("s");
    }
    match style(span, "vertical-align").as_deref() {
        Some("super") => tags.push("sup"),
        Some("sub") => tags.push("sub"),
        _ => {}
    }
    let family = style(span, "font-family").unwrap_or_default();
    if !context.pre && is_monospace(&family) {
        tags.push("code");
    }
    tags
}

fn is_monospace(family: &str) -> bool {
    family.contains("source code")
        || family
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| MONOSPACE.contains(&word))
}

fn is_bold(weight: &str) -> bool {
    matches!(weight, "bold" | "bolder") || weight.parse::<u16>().is_ok_and(|weight| weight >= 600)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, render};

    fn tagged(html: &str) -> String {
        render::fragment(&to_tags(parse::html(html)))
    }

    #[test]
    fn wraps_styled_spans_in_matching_tags() {
        assert_eq!(
            tagged(
                r#"<span style="font-weight:700;font-style:italic">a</span><span style="text-decoration:underline line-through">b</span><span style="vertical-align:super">c</span><span style="font-family:'Courier New'">d</span>"#
            ),
            r#"<strong><em><span style="font-weight:700;font-style:italic">a</span></em></strong><u><s><span style="text-decoration:underline line-through">b</span></s></u><sup><span style="vertical-align:super">c</span></sup><code><span style="font-family:'Courier New'">d</span></code>"#
        );
    }

    #[test]
    fn leaves_normal_weight_bold_in_headings_and_underline_in_links() {
        let html = r#"<span style="font-weight:400">n</span><h2><span style="font-weight:700">T</span></h2><a href="x"><span style="text-decoration:underline">l</span></a>"#;
        assert_eq!(tagged(html), html);
    }

    #[test]
    fn treats_only_whole_monospace_font_names_as_code() {
        let html = r#"<span style="font-family:'Monotype Corsiva'">a</span>"#;
        assert_eq!(tagged(html), html);
        assert_eq!(
            tagged(r#"<span style="font-family:'Roboto Mono'">b</span>"#),
            r#"<code><span style="font-family:'Roboto Mono'">b</span></code>"#
        );
    }
}
