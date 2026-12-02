use crate::Options;
use crate::dom::{Element, Node};

const TABLE_ATTRS: &str = " border=\"1\" cellspacing=\"0\" cellpadding=\"6\" style=\"border-collapse: collapse; width: 100%; table-layout: fixed\"";
const CELL_STYLE: &str =
    "border: 1px solid #808080; padding: 6px; text-align: left; vertical-align: top";
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// Serializes top-level blocks one per line, inside a font wrapper when a font or size is set.
/// Tables get visible borders and padding so they stay tables when pasted into other apps.
pub fn html(nodes: &[Node], options: &Options) -> String {
    let body = nodes
        .iter()
        .map(|node| {
            let mut out = String::new();
            write_node(node, true, &mut out);
            out
        })
        .collect::<Vec<_>>()
        .join("\n");
    match font_style(options) {
        Some(style) => format!("<div style=\"{style}\">{body}</div>"),
        None => body,
    }
}

/// Serializes nodes back to HTML exactly as they are, with nothing added between them.
pub fn fragment(nodes: &[Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        write_node(node, false, &mut out);
    }
    out
}

fn font_style(options: &Options) -> Option<String> {
    let family = options
        .font
        .as_deref()
        .map(|font| font.replace(|c: char| "'\"\\;<>&{}".contains(c), ""))
        .filter(|font| !font.trim().is_empty())
        .map(|font| format!("font-family: '{}'", font.trim()));
    let size = options
        .font_size
        .filter(|size| size.is_finite() && *size > 0.0)
        .map(|size| format!("font-size: {size}pt"));
    let parts: Vec<String> = family.into_iter().chain(size).collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

fn write_node(node: &Node, decorated: bool, out: &mut String) {
    match node {
        Node::Text(text) => escape(text, false, out),
        Node::Element(element) => write_element(element, decorated, out),
    }
}

fn write_element(element: &Element, decorated: bool, out: &mut String) {
    out.push('<');
    out.push_str(&element.name);
    for (name, value) in &element.attrs {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        escape(value, true, out);
        out.push('"');
    }
    if decorated {
        write_presentation(&element.name, out);
    }
    out.push('>');
    if VOID.contains(&element.name.as_str()) {
        return;
    }
    for child in &element.children {
        write_node(child, decorated, out);
    }
    out.push_str("</");
    out.push_str(&element.name);
    out.push('>');
}

fn write_presentation(name: &str, out: &mut String) {
    match name {
        "table" => out.push_str(TABLE_ATTRS),
        "td" => out.push_str(&format!(" style=\"{CELL_STYLE}\"")),
        "th" => out.push_str(&format!(" style=\"{CELL_STYLE}; font-weight: bold\"")),
        _ => {}
    }
}
fn escape(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn rendered(html_source: &str, options: &Options) -> String {
        html(&parse::html(html_source), options)
    }

    #[test]
    fn writes_one_top_level_block_per_line_and_escapes() {
        assert_eq!(
            rendered(
                "<p>a &amp; b &lt;c&gt;</p><p><a href=\"?a=1&amp;b=&quot;\">x</a><br><img src=\"i\" alt=\"\"></p>",
                &Options::default()
            ),
            "<p>a &amp; b &lt;c&gt;</p>\n<p><a href=\"?a=1&amp;b=&quot;\">x</a><br><img src=\"i\" alt=\"\"></p>"
        );
    }

    #[test]
    fn gives_tables_borders_and_padding_in_rich_output_only() {
        let source = "<table><tbody><tr><th>h</th></tr><tr><td>1</td></tr></tbody></table>";
        let rich = rendered(source, &Options::default());
        assert!(rich.starts_with("<table border=\"1\" cellspacing=\"0\" cellpadding=\"6\""));
        assert!(rich.contains("<th style=\"border: 1px solid #808080; padding: 6px; text-align: left; vertical-align: top; font-weight: bold\">h</th>"));
        assert!(rich.contains("<td style=\"border: 1px solid #808080; padding: 6px; text-align: left; vertical-align: top\">1</td>"));
        assert_eq!(fragment(&parse::html(source)), source);
    }
    #[test]
    fn wraps_in_the_chosen_font_and_size() {
        let options = Options {
            font: Some("Inter".into()),
            font_size: Some(11.5),
            ..Options::default()
        };
        assert_eq!(
            rendered("<p>a</p>", &options),
            "<div style=\"font-family: 'Inter'; font-size: 11.5pt\"><p>a</p></div>"
        );
    }

    #[test]
    fn strips_characters_that_could_break_out_of_the_style() {
        let options = Options {
            font: Some("A\"; color: red'<".into()),
            ..Options::default()
        };
        assert_eq!(
            rendered("<p>a</p>", &options),
            "<div style=\"font-family: 'A color: red'\"><p>a</p></div>"
        );
    }
}
