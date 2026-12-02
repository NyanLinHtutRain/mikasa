use crate::dom::{Element, Node};
/// Gives every table equal row widths and a header row.
pub fn repair(nodes: Vec<Node>) -> Vec<Node> {
    nodes.into_iter().map(repair_node).collect()
}
fn repair_node(node: Node) -> Node {
    let Node::Element(mut element) = node else {
        return node;
    };
    element.children = repair(std::mem::take(&mut element.children));
    if element.name == "table" {
        repair_table(&mut element);
    }
    Node::Element(element)
}
fn repair_table(table: &mut Element) {
    let mut rows = Vec::new();
    collect_rows(&mut table.children, &mut rows);
    if rows.len() < 2 {
        return;
    }
    let has_header = rows.iter().any(|row| has_cell(row, "th"));
    if !has_header {
        rename_cells(rows[0], "th");
    }
    if rows.iter().any(|row| spans_rows(row)) {
        return;
    }
    let width = rows.iter().map(|row| row_width(row)).max().unwrap_or(0);
    for row in rows {
        let name = if is_header_row(row) { "th" } else { "td" };
        for _ in row_width(row)..width {
            row.children.push(Node::element(name, Vec::new()));
        }
    }
}
fn collect_rows<'a>(nodes: &'a mut [Node], rows: &mut Vec<&'a mut Element>) {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        match element.name.as_str() {
            "tr" => rows.push(element),
            "thead" | "tbody" | "tfoot" => collect_rows(&mut element.children, rows),
            _ => {}
        }
    }
}
fn cells(row: &Element) -> impl Iterator<Item = &Element> {
    row.children.iter().filter_map(|node| match node {
        Node::Element(cell) if matches!(cell.name.as_str(), "td" | "th") => Some(cell),
        _ => None,
    })
}
fn has_cell(row: &Element, name: &str) -> bool {
    cells(row).any(|cell| cell.name == name)
}
fn is_header_row(row: &Element) -> bool {
    cells(row).next().is_some() && cells(row).all(|cell| cell.name == "th")
}
fn span(cell: &Element, name: &str) -> usize {
    cell.attr(name)
        .and_then(|value| value.trim().parse().ok())
        .filter(|span| *span > 0)
        .unwrap_or(1)
}
fn row_width(row: &Element) -> usize {
    cells(row).map(|cell| span(cell, "colspan")).sum()
}
fn spans_rows(row: &Element) -> bool {
    cells(row).any(|cell| span(cell, "rowspan") > 1)
}
fn rename_cells(row: &mut Element, name: &str) {
    for node in &mut row.children {
        if let Node::Element(cell) = node
            && cell.name == "td"
        {
            cell.name = name.to_owned();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    fn repaired(html: &str) -> Vec<Node> {
        repair(parse::html(html))
    }
    #[test]
    fn pads_short_rows_and_promotes_the_first_row() {
        assert_eq!(
            repaired("<table><tr><td>a</td><td>b</td><td>c</td></tr><tr><td>1</td></tr></table>"),
            parse::html(
                "<table><tbody><tr><th>a</th><th>b</th><th>c</th></tr><tr><td>1</td><td></td><td></td></tr></tbody></table>"
            )
        );
    }
    #[test]
    fn pads_a_short_header_row_with_header_cells() {
        assert_eq!(
            repaired(
                "<table><thead><tr><th>a</th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table>"
            ),
            parse::html(
                "<table><thead><tr><th>a</th><th></th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table>"
            )
        );
    }
    #[test]
    fn counts_colspan_as_columns() {
        assert_eq!(
            repaired(
                "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td colspan=\"2\">1</td></tr></tbody></table>"
            ),
            parse::html(
                "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td colspan=\"2\">1</td></tr></tbody></table>"
            )
        );
    }
    #[test]
    fn leaves_rows_alone_when_cells_span_rows() {
        assert_eq!(
            repaired(
                "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td rowspan=\"2\">1</td><td>2</td></tr><tr><td>3</td></tr></tbody></table>"
            ),
            parse::html(
                "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td rowspan=\"2\">1</td><td>2</td></tr><tr><td>3</td></tr></tbody></table>"
            )
        );
    }
    #[test]
    fn leaves_one_row_tables_alone() {
        assert_eq!(
            repaired("<table><tr><td>a</td></tr></table>"),
            parse::html("<table><tbody><tr><td>a</td></tr></tbody></table>")
        );
    }
}
