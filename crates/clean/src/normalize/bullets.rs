use std::mem::take;

use crate::dom::{Node, leading_text};

const BULLETS: &[char] = &[
    '•', '◦', '▪', '▫', '‣', '⁃', '●', '○', '■', '□', '◆', '◇', '►', '▸', '∙', '·',
];
// These count as bullets only when a space follows, so `-5` or `**bold**` stay text.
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
    for node in nodes.into_iter().flat_map(split_bullet_lines) {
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

fn line_starts_with_bullet(line: &mut [Node]) -> bool {
    leading_text(line).is_some_and(|text| starts_with_bullet(text))
}
// Gives each bullet line of a `<br>`-separated paragraph its own paragraph; other lines stay joined.
fn split_bullet_lines(node: Node) -> Vec<Node> {
    let Node::Element(element) = node else {
        return vec![node];
    };
    if element.name != "p" || !element.children.iter().any(|child| child.is_named("br")) {
        return vec![Node::Element(element)];
    }
    let mut lines = vec![Vec::new()];
    for child in element.children.iter().cloned() {
        if child.is_named("br") {
            lines.push(Vec::new());
        } else if let Some(line) = lines.last_mut() {
            line.push(child);
        }
    }
    if !lines.iter_mut().any(|line| line_starts_with_bullet(line)) {
        return vec![Node::Element(element)];
    }
    let mut out = Vec::new();
    let mut plain: Vec<Node> = Vec::new();
    for mut line in lines
        .into_iter()
        .filter(|line| line.iter().any(Node::has_content))
    {
        if line_starts_with_bullet(&mut line) {
            flush_plain(&mut plain, &mut out);
            out.push(Node::element("p", line));
        } else {
            if !plain.is_empty() {
                plain.push(Node::element("br", Vec::new()));
            }
            plain.append(&mut line);
        }
    }
    flush_plain(&mut plain, &mut out);
    out
}
fn flush_plain(plain: &mut Vec<Node>, out: &mut Vec<Node>) {
    if !plain.is_empty() {
        out.push(Node::element("p", take(plain)));
    }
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
    fn splits_break_separated_bullet_lines_into_items() {
        assert_eq!(
            fix(parse::html("<p>Shopping:<br>• milk<br>\n• eggs</p>")),
            parse::html("<p>Shopping:</p><ul><li>milk</li><li>eggs</li></ul>")
        );
    }
    #[test]
    fn keeps_break_separated_lines_without_bullets() {
        assert_eq!(
            fix(parse::html("<p>one<br>two</p>")),
            parse::html("<p>one<br>two</p>")
        );
    }
    #[test]
    fn leaves_dashes_inside_code_spans() {
        assert_eq!(
            fix(parse::html("<p><code>- flag</code> is a flag</p>")),
            parse::html("<p><code>- flag</code> is a flag</p>")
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
