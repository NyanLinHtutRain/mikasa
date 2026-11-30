use crate::dom::{Element, Node};

/// Plain text: blank lines between blocks, `- ` and `1. ` list markers, tab-separated table cells.
pub fn text(nodes: &[Node]) -> String {
    blocks(nodes)
}

fn blocks(nodes: &[Node]) -> String {
    let mut parts = Vec::new();
    let mut line = String::new();
    for node in nodes {
        match node {
            Node::Element(element) if node.is_block() => {
                parts.push(line.trim().to_owned());
                line.clear();
                parts.push(block(element));
            }
            node => inline(node, &mut line),
        }
    }
    parts.push(line.trim().to_owned());
    parts
        .iter()
        .map(|part| part.trim_matches('\n'))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn block(element: &Element) -> String {
    match element.name.as_str() {
        "ul" | "ol" => list(element),
        "blockquote" => indent(&blocks(&element.children), "> ", "> "),
        "pre" => {
            let mut raw = String::new();
            inline_children(element, &mut raw);
            raw.trim_end().to_owned()
        }
        "table" => table(element),
        "hr" => "---".to_owned(),
        _ => blocks(&element.children),
    }
}

fn inline(node: &Node, line: &mut String) {
    match node {
        Node::Text(text) => line.push_str(text),
        Node::Element(element) => match element.name.as_str() {
            "br" => line.push('\n'),
            "img" => line.push_str(element.attr("alt").unwrap_or_default()),
            _ => inline_children(element, line),
        },
    }
}

fn inline_children(element: &Element, line: &mut String) {
    for child in &element.children {
        inline(child, line);
    }
}

fn list(element: &Element) -> String {
    let items = element.children.iter().filter_map(|child| match child {
        Node::Element(item) if item.name == "li" => Some(item),
        _ => None,
    });
    items
        .enumerate()
        .map(|(index, item)| {
            let marker = if element.name == "ol" {
                format!("{}. ", index + 1)
            } else {
                "- ".to_owned()
            };
            let body = blocks(&item.children).replace("\n\n", "\n");
            indent(&body, &marker, &" ".repeat(marker.len()))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn indent(body: &str, first: &str, rest: &str) -> String {
    body.lines()
        .enumerate()
        .map(|(index, line)| {
            let prefix = if index == 0 { first } else { rest };
            format!("{prefix}{line}").trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn table(element: &Element) -> String {
    let mut rows = Vec::new();
    collect_rows(&element.children, &mut rows);
    rows.join("\n")
}

fn collect_rows(nodes: &[Node], rows: &mut Vec<String>) {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        match element.name.as_str() {
            "tr" => rows.push(row(element)),
            "caption" => rows.push(blocks(&element.children)),
            _ => collect_rows(&element.children, rows),
        }
    }
}

fn row(element: &Element) -> String {
    element
        .children
        .iter()
        .filter_map(|child| match child {
            Node::Element(cell) if matches!(cell.name.as_str(), "td" | "th") => {
                Some(blocks(&cell.children).replace('\n', " "))
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\t")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn plain(html: &str) -> String {
        text(&parse::html(html))
    }

    #[test]
    fn separates_blocks_with_blank_lines_and_keeps_breaks() {
        assert_eq!(
            plain("<h1>Title</h1><p>One<br>two</p><p>Three</p>"),
            "Title\n\nOne\ntwo\n\nThree"
        );
    }

    #[test]
    fn writes_list_markers_with_nesting() {
        assert_eq!(
            plain("<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul><ol><li>x</li><li>y</li></ol>"),
            "- a\n  - b\n- c\n\n1. x\n2. y"
        );
    }

    #[test]
    fn quotes_code_and_tables() {
        assert_eq!(
            plain(
                "<blockquote><p>q1</p><p>q2</p></blockquote><pre><code>a\n  b\n</code></pre><table><tr><th>h1</th><th>h2</th></tr><tr><td>1</td><td>2</td></tr></table>"
            ),
            "> q1\n>\n> q2\n\na\n  b\n\nh1\th2\n1\t2"
        );
    }

    #[test]
    fn uses_alt_text_for_images_and_text_for_links() {
        assert_eq!(
            plain("<p><a href=\"https://x\">link</a> <img src=\"i\" alt=\"chart\"></p>"),
            "link chart"
        );
    }
}
