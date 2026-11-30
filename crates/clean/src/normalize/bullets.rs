use std::mem::take;

use crate::dom::{Node, leading_text};

const BULLETS: &[char] = &[
    '•', '◦', '▪', '▫', '‣', '⁃', '●', '○', '■', '□', '◆', '◇', '►', '▸', '∙', '·',
];
/// These count as bullets only when a space follows, so `-5` or `**bold**` stay text.
const DASHES: &[char] = &['-', '*', '–'];

pub fn starts_with_bullet(text: &str) -> bool {
    bullet_len(text.trim_start()).is_some()
}

fn bullet_len(text: &str) -> Option<usize> {
    let mut chars = text.chars();
    let first = chars.next()?;
    let rest = chars.as_str();
    let after = rest.trim_start();
    let spaced = after.len() < rest.len();
    let is_bullet = BULLETS.contains(&first) || (DASHES.contains(&first) && spaced);
    (is_bullet && !after.is_empty()).then(|| text.len() - after.len())
}

fn strip_bullet(children: &mut [Node]) -> bool {
    let Some(text) = leading_text(children) else {
        return false;
    };
    let trimmed = text.trim_start();
    let Some(len) = bullet_len(trimmed) else {
        return false;
    };
    *text = trimmed[len..].to_owned();
    true
}

/// Turns runs of paragraphs that start with bullet characters into one list.
pub fn fix(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut items = Vec::new();
    for node in nodes {
        match node {
            Node::Element(mut element) => {
                element.children = fix(take(&mut element.children));
                if element.name == "li" {
                    strip_bullet(&mut element.children);
                } else if element.name == "p" && strip_bullet(&mut element.children) {
                    items.push(Node::element("li", element.children));
                    continue;
                }
                flush(&mut items, &mut out);
                out.push(Node::Element(element));
            }
            Node::Text(text) if text.trim().is_empty() && !items.is_empty() => {}
            text => {
                flush(&mut items, &mut out);
                out.push(text);
            }
        }
    }
    flush(&mut items, &mut out);
    out
}

fn flush(items: &mut Vec<Node>, out: &mut Vec<Node>) {
    if !items.is_empty() {
        out.push(Node::element("ul", take(items)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn recognizes_bullets_but_not_dashes_without_a_space() {
        assert!(starts_with_bullet("  • one"));
        assert!(starts_with_bullet("◦two"));
        assert!(starts_with_bullet("- three"));
        assert!(!starts_with_bullet("-5 degrees"));
        assert!(!starts_with_bullet("**bold**"));
        assert!(!starts_with_bullet("•"));
    }

    #[test]
    fn turns_mixed_bullet_paragraphs_into_a_list() {
        assert_eq!(
            fix(parse::html(
                "<p>Intro</p><p>• one</p>\n<p><strong>◦ two</strong></p><p>– three</p><p>End</p>"
            )),
            parse::html(
                "<p>Intro</p><ul><li>one</li><li><strong>two</strong></li><li>three</li></ul><p>End</p>"
            )
        );
    }

    #[test]
    fn strips_literal_bullets_inside_list_items() {
        assert_eq!(
            fix(parse::html("<ul><li>• a</li><li>▪ b</li></ul>")),
            parse::html("<ul><li>a</li><li>b</li></ul>")
        );
    }
}
