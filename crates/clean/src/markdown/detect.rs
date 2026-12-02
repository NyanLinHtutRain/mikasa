// Bare code often has `# comment` lines, so a third of code-like lines vetoes the weaker signals.
const CODE_SHARE: usize = 3;
const CODE_ENDINGS: &[char] = &[';', '{', '}', ')', '('];
const CODE_STARTS: &[&str] = &[
    "def ",
    "import ",
    "fn ",
    "pub fn ",
    "const ",
    "var ",
    "function ",
    "class ",
    "#include",
    "#!",
];

#[derive(Default)]
struct Signals {
    fence: bool,
    table: bool,
    heading: bool,
    link: bool,
    strong: bool,
    list: bool,
    quote: bool,
    code_span: bool,
    code_lines: usize,
    lines: usize,
}

/// A closed fence or table always counts; other syntax only counts in text that does not read as code.
pub fn is_markdown(text: &str) -> bool {
    let signals = scan(text);
    if signals.fence || signals.table {
        return true;
    }
    if signals.code_lines * CODE_SHARE >= signals.lines {
        return false;
    }
    let weak = [signals.list, signals.quote, signals.code_span]
        .iter()
        .filter(|hint| **hint)
        .count();
    signals.heading || signals.link || signals.strong || weak >= 2
}

fn scan(text: &str) -> Signals {
    let mut signals = Signals::default();
    let mut open_fence: Option<&str> = None;
    let mut previous = "";
    for line in text.lines().map(str::trim_end) {
        let trimmed = line.trim_start();
        if let Some(fence) = fence_marker(trimmed) {
            match open_fence {
                Some(open) if fence.starts_with(open) && trimmed.len() == fence.len() => {
                    signals.fence = true;
                    open_fence = None;
                }
                Some(_) => {}
                None => open_fence = Some(fence),
            }
            continue;
        }
        if open_fence.is_some() || trimmed.is_empty() {
            previous = trimmed;
            continue;
        }
        signals.lines += 1;
        signals.table |= is_table_delimiter(trimmed) && previous.contains('|');
        signals.heading |= is_heading(trimmed);
        signals.list |= is_list_item(trimmed);
        signals.quote |= trimmed.starts_with("> ");
        signals.link |= has_link(trimmed);
        signals.strong |= has_strong(trimmed, "**") || has_strong(trimmed, "__");
        signals.code_span |= has_code_span(trimmed);
        if is_code_like(trimmed) {
            signals.code_lines += 1;
        }
        previous = trimmed;
    }
    signals
}

pub(super) fn fence_marker(line: &str) -> Option<&str> {
    ['`', '~'].into_iter().find_map(|mark| {
        let len = line.len() - line.trim_start_matches(mark).len();
        (len >= 3).then(|| &line[..len])
    })
}

fn is_heading(line: &str) -> bool {
    let hashes = line.len() - line.trim_start_matches('#').len();
    (1..=6).contains(&hashes)
        && line[hashes..].starts_with(' ')
        && !line[hashes..].trim().is_empty()
}

fn is_list_item(line: &str) -> bool {
    let numbered = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let ordered = numbered.len() < line.len() && numbered.starts_with(". ");
    ordered || ["- ", "* ", "+ "].iter().any(|mark| line.starts_with(mark))
}

pub(super) fn is_table_delimiter(line: &str) -> bool {
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    line.contains('|')
        && cells.iter().all(|cell| {
            let dashes = cell.trim_matches(':');
            !dashes.is_empty() && dashes.chars().all(|c| c == '-')
        })
}

fn has_link(line: &str) -> bool {
    line.match_indices("](").any(|(index, _)| {
        let label = &line[..index];
        let target = &line[index + 2..];
        label.contains('[') && target.contains(')') && !target.starts_with([' ', ')'])
    })
}

fn has_strong(line: &str, mark: &str) -> bool {
    let mut rest = line;
    while let Some(start) = rest.find(mark) {
        let before = rest[..start].chars().next_back();
        let after = &rest[start + mark.len()..];
        let opens = before.is_none_or(|c| !c.is_alphanumeric());
        if opens && let Some(end) = after.find(mark) {
            let inner = &after[..end];
            let next = after[end + mark.len()..].chars().next();
            let tight = !inner.starts_with(' ') && !inner.ends_with(' ') && !inner.is_empty();
            if tight && next.is_none_or(|c| !c.is_alphanumeric()) {
                return true;
            }
        }
        rest = after;
    }
    false
}

fn has_code_span(line: &str) -> bool {
    let mut parts = line.split('`');
    parts.next();
    let inner: Vec<&str> = parts.collect();
    inner.len() >= 2 && inner.iter().step_by(2).any(|code| !code.trim().is_empty())
}

fn is_code_like(line: &str) -> bool {
    line.ends_with(CODE_ENDINGS)
        || line.ends_with("):")
        || line.contains(" = ")
        || CODE_STARTS.iter().any(|start| line.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_typical_markdown() {
        let samples = [
            "# Plan\n\nWe ship on Friday.",
            "Steps:\n\n```\ncargo build\n```",
            "| Name | Size |\n| --- | ---: |\n| a | 1 |",
            "a | b\n-|-\n1 | 2",
            "See [the docs](https://example.com) first.",
            "This is **important** to know.",
            "Use `npm run check` before pushing:\n\n- format\n- lint",
            "> quoted line\n\n1. first\n2. second",
            "Done.\n\n~~~rust\nlet x = 1;\nprintln!(\"{x}\");\n~~~",
        ];
        for sample in samples {
            assert!(is_markdown(sample), "{sample}");
        }
    }

    #[test]
    fn leaves_plain_prose_alone() {
        let samples = [
            "Hi team,\n\nThe meeting moved to 3 pm. Bring the notes.\n\nThanks",
            "Shopping:\n- milk\n- eggs",
            "Prices went up 5*3 times, see note [1] (page 2).",
            "We use C# and F# at work. Call me at #4521.",
            "The 2x2 grid uses snake_case_names and a__b style.",
            "A single `tick here.",
        ];
        for sample in samples {
            assert!(!is_markdown(sample), "{sample}");
        }
    }

    #[test]
    fn leaves_bare_code_alone() {
        let samples = [
            "# Compute the total\ntotal = sum(values)\nprint(total)",
            "#include <stdio.h>\nint main(void) {\n  return 0;\n}",
            "def area(r):\n    # pi times r squared\n    return 3.14 * r**2",
            "function add(a, b) {\n  // **not** markdown\n  return a + b;\n}",
            "x = a**2 + b**2",
        ];
        for sample in samples {
            assert!(!is_markdown(sample), "{sample}");
        }
    }
}
