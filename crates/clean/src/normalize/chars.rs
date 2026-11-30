use crate::dom::Node;

/// Zero-width joiners stay: emoji sequences and some scripts need them.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}' | '\u{034F}' | '\u{180E}' | '\u{200B}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}'
    )
}

/// The ideographic space is left alone because CJK text uses it on purpose.
fn is_odd_space(c: char) -> bool {
    matches!(
        c,
        '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}'
    )
}

pub fn fix(nodes: Vec<Node>) -> Vec<Node> {
    nodes.into_iter().map(fix_node).collect()
}

fn fix_node(node: Node) -> Node {
    match node {
        Node::Text(text) => Node::Text(fix_text(&text)),
        Node::Element(mut element) => {
            element.children = fix(element.children);
            Node::Element(element)
        }
    }
}

fn fix_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter(|&c| !is_invisible(c))
        .map(|c| match c {
            '\r' => '\n',
            c if is_odd_space(c) => ' ',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_zero_width_characters_and_soft_hyphens() {
        assert_eq!(fix_text("a\u{200B}b\u{FEFF}c\u{00AD}d\u{2060}e"), "abcde");
    }

    #[test]
    fn keeps_zero_width_joiners_in_emoji() {
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        assert_eq!(fix_text(family), family);
    }

    #[test]
    fn turns_non_breaking_and_typographic_spaces_into_spaces() {
        assert_eq!(fix_text("a\u{00A0}b\u{2009}c\u{202F}d"), "a b c d");
    }

    #[test]
    fn leaves_smart_quotes_and_ideographic_spaces() {
        assert_eq!(
            fix_text("\u{201C}hi\u{201D}\u{3000}"),
            "\u{201C}hi\u{201D}\u{3000}"
        );
    }

    #[test]
    fn normalizes_line_endings() {
        assert_eq!(fix_text("a\r\nb\rc"), "a\nb\nc");
    }
}
