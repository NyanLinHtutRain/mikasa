//! Tables rebuilt from MuPDF's text layout, one sheet per PDF page, written as a flat ODS.
use serde::Deserialize;
use std::fmt::Write;

const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.spreadsheet"><office:body><office:spreadsheet>"#;
const FOOTER: &str = "</office:spreadsheet></office:body></office:document>\n";

#[derive(Deserialize)]
struct Document {
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    blocks: Vec<Block>,
}

#[derive(Deserialize)]
struct Block {
    #[serde(default)]
    lines: Vec<Line>,
}

#[derive(Deserialize)]
struct Line {
    bbox: Bbox,
    y: f64,
    font: Font,
    text: String,
}

#[derive(Deserialize)]
struct Bbox {
    x: f64,
    w: f64,
}

#[derive(Deserialize)]
struct Font {
    size: f64,
}

struct Cell {
    left: f64,
    right: f64,
    text: String,
}

/// Rows of cell texts, top to bottom; an empty text is an empty cell.
pub(super) type Sheet = Vec<Vec<String>>;

/// Reads `mutool draw -F stext.json` output into one sheet per page.
pub(super) fn sheets(stext: &str) -> Result<Vec<Sheet>, serde_json::Error> {
    let document: Document = serde_json::from_str(stext)?;
    Ok(document.pages.into_iter().map(sheet).collect())
}

fn sheet(page: Page) -> Sheet {
    let rows = rows(page);
    let columns = columns(&rows);
    rows.into_iter().map(|row| place(row, &columns)).collect()
}

/// Lines whose baselines are within half a font size of a row's first line join that row.
fn rows(page: Page) -> Vec<Vec<Cell>> {
    let mut lines: Vec<Line> = page
        .blocks
        .into_iter()
        .flat_map(|block| block.lines)
        .filter(|line| !line.text.trim().is_empty())
        .collect();
    lines.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut rows: Vec<(f64, Vec<Cell>)> = Vec::new();
    for line in lines {
        let cell = Cell {
            left: line.bbox.x,
            right: line.bbox.x + line.bbox.w,
            text: line.text.trim().to_owned(),
        };
        match rows.last_mut() {
            Some((baseline, cells)) if line.y - *baseline <= line.font.size / 2.0 => {
                cells.push(cell);
            }
            _ => rows.push((line.y, vec![cell])),
        }
    }
    let mut rows: Vec<Vec<Cell>> = rows.into_iter().map(|(_, cells)| cells).collect();
    for cells in &mut rows {
        cells.sort_by(|a, b| a.left.total_cmp(&b.left));
    }
    rows
}

/// Columns are the joined horizontal extents of cells in rows of two or more cells,
/// so one wide title line does not merge every column.
fn columns(rows: &[Vec<Cell>]) -> Vec<(f64, f64)> {
    let mut extents: Vec<(f64, f64)> = rows
        .iter()
        .filter(|cells| cells.len() > 1)
        .flatten()
        .map(|cell| (cell.left, cell.right))
        .collect();
    extents.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut columns: Vec<(f64, f64)> = Vec::new();
    for (left, right) in extents {
        match columns.last_mut() {
            Some(column) if left <= column.1 => column.1 = column.1.max(right),
            _ => columns.push((left, right)),
        }
    }
    columns
}

/// Puts each cell in the column after every column that ends left of it.
fn place(row: Vec<Cell>, columns: &[(f64, f64)]) -> Vec<String> {
    let mut texts: Vec<String> = Vec::new();
    for cell in row {
        let column = columns.iter().filter(|span| span.1 < cell.left).count();
        if texts.len() <= column {
            texts.resize(column + 1, String::new());
        }
        let text = &mut texts[column];
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&cell.text);
    }
    texts
}

/// A flat ODS spreadsheet with one table per sheet, named "Page 1", "Page 2" and so on.
pub(super) fn flat_ods(sheets: &[Sheet]) -> String {
    let mut xml = String::from(HEADER);
    for (index, sheet) in sheets.iter().enumerate() {
        let _ = write!(xml, r#"<table:table table:name="Page {}">"#, index + 1);
        for row in sheet {
            xml.push_str("<table:table-row>");
            for text in row {
                push_cell(&mut xml, text);
            }
            xml.push_str("</table:table-row>");
        }
        if sheet.is_empty() {
            xml.push_str("<table:table-row><table:table-cell/></table:table-row>");
        }
        xml.push_str("</table:table>");
    }
    xml.push_str(FOOTER);
    xml
}

fn push_cell(xml: &mut String, text: &str) {
    if text.is_empty() {
        xml.push_str("<table:table-cell/>");
        return;
    }
    let escaped = escape(text);
    let _ = match number(text) {
        Some(value) => write!(
            xml,
            r#"<table:table-cell office:value-type="float" office:value="{value}"><text:p>{escaped}</text:p></table:table-cell>"#
        ),
        None => write!(
            xml,
            r#"<table:table-cell office:value-type="string"><text:p>{escaped}</text:p></table:table-cell>"#
        ),
    };
}

/// Plain decimal numbers such as `-12.5`; codes with leading zeros like `007` stay text.
pub(crate) fn number(text: &str) -> Option<f64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let plain = digits.starts_with(|c: char| c.is_ascii_digit())
        && digits
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.');
    let leading_zero = digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0.");
    if !plain || leading_zero {
        return None;
    }
    text.parse().ok()
}

pub(crate) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            c if c.is_control() => {}
            c => escaped.push(c),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(x: f64, width: f64, baseline: f64, text: &str) -> serde_json::Value {
        json!({"bbox": {"x": x, "y": baseline - 9.0, "w": width, "h": 9}, "x": x, "y": baseline, "font": {"size": 12}, "text": text})
    }

    fn layout(pages: Vec<Vec<serde_json::Value>>) -> String {
        let pages: Vec<_> = pages
            .into_iter()
            .map(|lines| json!({"blocks": [{"type": "text", "lines": lines}, {"type": "image"}]}))
            .collect();
        json!({ "pages": pages }).to_string()
    }

    #[test]
    fn lines_on_one_baseline_form_rows_and_aligned_lines_form_columns() {
        let stext = layout(vec![
            vec![
                line(20.0, 200.0, 20.0, "Quarterly report for all regions"),
                line(170.0, 41.0, 40.0, "Amount"),
                line(20.0, 32.0, 40.0, "Name"),
                line(270.0, 20.0, 41.0, "City"),
                line(20.0, 45.0, 60.0, "Ann Lee"),
                line(172.0, 6.0, 60.0, "3"),
                line(270.0, 52.0, 60.0, "New York"),
                line(20.0, 20.0, 80.0, "Bob"),
                line(165.0, 22.0, 80.0, "12.5"),
                line(300.0, 30.0, 120.0, "Total"),
            ],
            vec![],
        ]);
        let sheets = sheets(&stext).unwrap();
        let expected: Vec<Vec<&str>> = vec![
            vec!["Quarterly report for all regions"],
            vec!["Name", "Amount", "City"],
            vec!["Ann Lee", "3", "New York"],
            vec!["Bob", "12.5"],
            vec!["", "", "Total"],
        ];
        assert_eq!(sheets[0], expected);
        assert!(sheets[1].is_empty());
    }

    #[test]
    fn cells_sharing_a_column_are_joined() {
        let stext = layout(vec![vec![
            line(20.0, 30.0, 20.0, "Ann"),
            line(60.0, 30.0, 20.0, "Lee"),
            line(20.0, 70.0, 40.0, "Bob"),
            line(200.0, 10.0, 40.0, "4"),
        ]]);
        assert_eq!(
            sheets(&stext).unwrap()[0],
            [vec!["Ann Lee"], vec!["Bob", "4"]]
        );
    }

    #[test]
    fn numbers_are_numeric_cells_and_other_text_is_escaped() {
        let sheet: Sheet = vec![vec![
            "-12.5".into(),
            "007".into(),
            "A & <B>".into(),
            String::new(),
        ]];
        let xml = flat_ods(&[sheet, Vec::new()]);
        assert!(xml.contains(r#"office:value-type="float" office:value="-12.5""#));
        assert!(xml.contains(r#"office:value-type="string"><text:p>007<"#));
        assert!(xml.contains("<text:p>A &amp; &lt;B&gt;</text:p>"));
        assert!(
            xml.contains(
                r#"<table:table table:name="Page 2"><table:table-row><table:table-cell/>"#
            )
        );
        roxmltree::Document::parse(&xml).unwrap();
    }

    #[test]
    fn plain_decimals_are_numbers() {
        assert_eq!(number("3"), Some(3.0));
        assert_eq!(number("0.25"), Some(0.25));
        assert_eq!(number("-4"), Some(-4.0));
        for text in ["007", "1.2.3", "2024-01-05", "-", "1e5", "NaN", ".5"] {
            assert_eq!(number(text), None, "{text}");
        }
    }
}
