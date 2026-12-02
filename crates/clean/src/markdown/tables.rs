use super::detect::{fence_marker, is_table_delimiter};
#[derive(Clone, Copy, PartialEq)]
enum Align {
    None,
    Left,
    Right,
    Center,
}
/// Rewrites every pipe table outside code fences as an aligned table with equal columns and a separator row.
pub fn fix(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut open_fence: Option<&str> = None;
    let mut index = 0;
    while index < lines.len() {
        let trimmed = lines[index].trim_start();
        let run = match fence_marker(trimmed) {
            Some(fence) => {
                open_fence = match open_fence {
                    Some(open) if fence.starts_with(open) && trimmed.len() == fence.len() => None,
                    Some(open) => Some(open),
                    None => Some(fence),
                };
                0
            }
            None if open_fence.is_some() => 0,
            None => table_run(&lines[index..]),
        };
        if run == 0 {
            out.push(lines[index].to_owned());
            index += 1;
        } else {
            out.extend(rebuild(&lines[index..index + run]));
            index += run;
        }
    }
    let mut fixed = out.join("\n");
    if text.ends_with('\n') {
        fixed.push('\n');
    }
    fixed
}
/// Length of the table that starts at the first line, or 0 when the lines read as prose.
fn table_run(lines: &[&str]) -> usize {
    let run = lines
        .iter()
        .take_while(|line| line.contains('|') && fence_marker(line.trim_start()).is_none())
        .count();
    let rows = &lines[..run];
    let has_delimiter = rows
        .get(1)
        .is_some_and(|line| is_table_delimiter(line.trim()));
    let all_piped = rows.iter().all(|line| line.trim_start().starts_with('|'));
    if run >= 2 && (has_delimiter || all_piped) {
        run
    } else {
        0
    }
}
fn rebuild(lines: &[&str]) -> Vec<String> {
    let indent: String = lines[0].chars().take_while(|c| c.is_whitespace()).collect();
    let mut rows: Vec<Vec<String>> = lines.iter().map(|line| cells(line)).collect();
    let separator = is_table_delimiter(lines[1].trim()).then(|| rows.remove(1));
    let columns = rows.iter().map(Vec::len).max().unwrap_or(1);
    for row in &mut rows {
        row.resize(columns, String::new());
    }
    let aligns: Vec<Align> = (0..columns)
        .map(|column| {
            separator
                .as_ref()
                .and_then(|cells| cells.get(column))
                .map_or(Align::None, |cell| align(cell))
        })
        .collect();
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .max()
                .unwrap_or(0)
                .max(3)
        })
        .collect();
    let mut out = vec![line(&indent, &rows[0], &widths, &aligns)];
    out.push(separator_line(&indent, &widths, &aligns));
    out.extend(
        rows[1..]
            .iter()
            .map(|row| line(&indent, row, &widths, &aligns)),
    );
    out
}
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = match line.strip_suffix('|') {
        Some(rest) if !rest.ends_with('\\') => rest,
        _ => line,
    };
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut in_code = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                current.push(c);
                current.extend(chars.next());
            }
            '`' => {
                in_code = !in_code;
                current.push(c);
            }
            '|' if !in_code => cells.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    cells.push(current);
    cells
        .into_iter()
        .map(|cell| cell.trim().to_owned())
        .collect()
}
fn align(cell: &str) -> Align {
    match (cell.starts_with(':'), cell.ends_with(':')) {
        (true, true) if cell.len() > 1 => Align::Center,
        (true, _) => Align::Left,
        (_, true) => Align::Right,
        _ => Align::None,
    }
}
fn line(indent: &str, row: &[String], widths: &[usize], aligns: &[Align]) -> String {
    let cells: Vec<String> = row
        .iter()
        .zip(widths.iter().zip(aligns))
        .map(|(cell, (width, align))| match align {
            Align::Right => format!("{cell:>width$}"),
            _ => format!("{cell:<width$}"),
        })
        .collect();
    format!("{indent}| {} |", cells.join(" | "))
}
fn separator_line(indent: &str, widths: &[usize], aligns: &[Align]) -> String {
    let cells: Vec<String> = widths
        .iter()
        .zip(aligns)
        .map(|(width, align)| match align {
            Align::None => "-".repeat(*width),
            Align::Left => format!(":{}", "-".repeat(width - 1)),
            Align::Right => format!("{}:", "-".repeat(width - 1)),
            Align::Center => format!(":{}:", "-".repeat(width - 2)),
        })
        .collect();
    format!("{indent}| {} |", cells.join(" | "))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pads_short_rows() {
        assert_eq!(
            fix("| Name | Size | Note |\n|---|---|---|\n| a | 1 |\n| b |"),
            "| Name | Size | Note |\n| ---- | ---- | ---- |\n| a    | 1    |      |\n| b    |      |      |"
        );
    }
    #[test]
    fn widens_every_row_for_extra_cells() {
        assert_eq!(
            fix("| a | b |\n|---|---|\n| 1 | 2 | 3 |"),
            "| a   | b   |     |\n| --- | --- | --- |\n| 1   | 2   | 3   |"
        );
    }
    #[test]
    fn inserts_a_missing_separator() {
        assert_eq!(
            fix("| a | b |\n| 1 | 2 |"),
            "| a   | b   |\n| --- | --- |\n| 1   | 2   |"
        );
    }
    #[test]
    fn rebuilds_a_malformed_separator() {
        assert_eq!(
            fix("| a | b |\n|-|--|\n| 1 | 2 |"),
            "| a   | b   |\n| --- | --- |\n| 1   | 2   |"
        );
    }
    #[test]
    fn accepts_rows_without_outer_pipes() {
        assert_eq!(
            fix("a | b\n--|--\n1 | 2"),
            "| a   | b   |\n| --- | --- |\n| 1   | 2   |"
        );
    }
    #[test]
    fn keeps_escaped_pipes_and_pipes_in_code() {
        assert_eq!(
            fix("| a | b |\n|---|---|\n| x \\| y | `p|q` |"),
            "| a      | b     |\n| ------ | ----- |\n| x \\| y | `p|q` |"
        );
    }
    #[test]
    fn keeps_alignment_colons() {
        assert_eq!(
            fix("| a | b | c |\n|:--|--:|:-:|\n| 1 | 2 | 3 |"),
            "| a   |   b | c   |\n| :-- | --: | :-: |\n| 1   |   2 | 3   |"
        );
    }
    #[test]
    fn leaves_prose_with_a_pipe_alone() {
        let text = "Use a | b to choose.\nThen go on.\n";
        assert_eq!(fix(text), text);
    }
    #[test]
    fn leaves_tables_inside_fences_alone() {
        let text = "```\n| a | b |\n|-|-|\n| 1 |\n```\n";
        assert_eq!(fix(text), text);
    }
    #[test]
    fn keeps_text_around_the_table() {
        assert_eq!(
            fix("Intro\n\n| a | b |\n| 1 | 2 |\n\nOutro\n"),
            "Intro\n\n| a   | b   |\n| --- | --- |\n| 1   | 2   |\n\nOutro\n"
        );
    }
}
