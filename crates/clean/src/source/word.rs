use std::iter::Peekable;
use std::mem::take;

use super::{style, text_of};
use crate::dom::{Element, Node};

/// Word for macOS and Windows: Office namespaces and `Mso` paragraph classes.
pub const MARKERS: &[&str] = &[
    "urn:schemas-microsoft-com:office:word",
    "class=Mso",
    "class=\"Mso",
];

struct Item {
    list: String,
    level: u32,
    ordered: bool,
    children: Vec<Node>,
}

/// Turns runs of `mso-list` paragraphs into real, nested lists without the typed bullet markers.
pub fn fix(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut items = Vec::new();
    for node in nodes {
        match node {
            Node::Element(element) => match list_item(element) {
                Ok(item) => items.push(item),
                Err(mut element) => {
                    out.extend(build(take(&mut items)));
                    element.children = fix(take(&mut element.children));
                    out.push(Node::Element(element));
                }
            },
            Node::Text(text) if text.trim().is_empty() && !items.is_empty() => {}
            text => {
                out.extend(build(take(&mut items)));
                out.push(text);
            }
        }
    }
    out.extend(build(items));
    out
}

fn list_item(mut element: Element) -> Result<Item, Element> {
    let Some((list, level)) = (element.name == "p")
        .then(|| style(&element, "mso-list"))
        .flatten()
        .and_then(|value| parse_list(&value))
    else {
        return Err(element);
    };
    let marker = take_marker(&mut element.children).unwrap_or_default();
    Ok(Item {
        list,
        level,
        ordered: is_ordered(&marker),
        children: element.children,
    })
}

// `l0 level2 lfo1` names the list and the nesting level.
fn parse_list(value: &str) -> Option<(String, u32)> {
    let mut parts = value.split_whitespace();
    let list = parts.next().filter(|list| list.starts_with('l'))?;
    let level = parts.next()?.strip_prefix("level")?.parse().ok()?;
    Some((list.to_owned(), level))
}

fn take_marker(nodes: &mut Vec<Node>) -> Option<String> {
    for index in 0..nodes.len() {
        let Node::Element(element) = &mut nodes[index] else {
            continue;
        };
        if style(element, "mso-list").as_deref() == Some("ignore") {
            let mut marker = String::new();
            text_of(&element.children, &mut marker);
            nodes.remove(index);
            return Some(marker);
        }
        if let Some(marker) = take_marker(&mut element.children) {
            return Some(marker);
        }
    }
    None
}

fn is_ordered(marker: &str) -> bool {
    let marker = marker.trim_matches(|c: char| c.is_whitespace() || c == '(');
    marker
        .strip_suffix(['.', ')'])
        .is_some_and(|number| !number.is_empty() && number.chars().all(char::is_alphanumeric))
}

fn build(items: Vec<Item>) -> Vec<Node> {
    let level = items.iter().map(|item| item.level).min().unwrap_or(1);
    lists(&mut items.into_iter().peekable(), level)
}

fn lists(items: &mut Peekable<std::vec::IntoIter<Item>>, level: u32) -> Vec<Node> {
    let mut out: Vec<Element> = Vec::new();
    let mut current_list = String::new();
    while let Some(next_level) = items.peek().map(|item| item.level) {
        if next_level < level {
            break;
        }
        if next_level > level {
            let nested = lists(items, next_level);
            attach(&mut out, nested);
            continue;
        }
        let Some(item) = items.next() else { break };
        let name = if item.ordered { "ol" } else { "ul" };
        let same_list =
            out.last().is_some_and(|list| list.name == name) && current_list == item.list;
        if !same_list {
            out.push(Element {
                name: name.to_owned(),
                attrs: Vec::new(),
                children: Vec::new(),
            });
            current_list = item.list;
        }
        if let Some(list) = out.last_mut() {
            list.children.push(Node::element("li", item.children));
        }
    }
    out.into_iter().map(Node::Element).collect()
}

fn attach(out: &mut Vec<Element>, nested: Vec<Node>) {
    match out.last_mut().and_then(|list| list.children.last_mut()) {
        Some(Node::Element(item)) => item.children.extend(nested),
        _ => out.extend(nested.into_iter().filter_map(|node| match node {
            Node::Element(list) => Some(list),
            Node::Text(_) => None,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, render};

    fn fixed(html: &str) -> String {
        render::fragment(&fix(parse::html(html)))
    }

    fn item(list: &str, level: u32, marker: &str, text: &str) -> String {
        format!(
            "<p class=MsoListParagraph style='mso-list:{list} level{level} lfo1'><![if !supportLists]><span style='font-family:Symbol'><span style='mso-list:Ignore'>{marker}<span>&nbsp;&nbsp;</span></span></span><![endif]>{text}</p>\n"
        )
    }

    #[test]
    fn turns_list_paragraphs_into_nested_lists() {
        let html = [
            item("l0", 1, "·", "a"),
            item("l0", 2, "o", "b"),
            item("l0", 1, "·", "c"),
        ]
        .concat();
        assert_eq!(
            fixed(&format!(
                "<p class=MsoNormal>Intro</p>\n{html}<p class=MsoNormal>End</p>"
            )),
            "<p class=\"MsoNormal\">Intro</p>\n<ul><li><span style=\"font-family:Symbol\"></span>a<ul><li><span style=\"font-family:Symbol\"></span>b</li></ul></li><li><span style=\"font-family:Symbol\"></span>c</li></ul><p class=\"MsoNormal\">End</p>"
        );
    }

    #[test]
    fn numbered_markers_make_ordered_lists() {
        let html = [
            item("l1", 1, "1.", "a"),
            item("l1", 1, "2.", "b"),
            item("l2", 1, "·", "c"),
        ]
        .concat();
        assert_eq!(
            fixed(&html).replace("<span style=\"font-family:Symbol\"></span>", ""),
            "<ol><li>a</li><li>b</li></ol><ul><li>c</li></ul>"
        );
    }

    #[test]
    fn recognizes_list_markers() {
        assert!(is_ordered("1."));
        assert!(is_ordered("(a)"));
        assert!(is_ordered("iv.\u{a0}"));
        assert!(!is_ordered("·"));
        assert!(!is_ordered("o"));
        assert!(!is_ordered(""));
    }
}
