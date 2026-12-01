//! Markdown footnotes, which the cleaner does not know: set aside before cleaning, put back after.

/// Letters and digits only, so cleaning leaves it unchanged.
const TOKEN: &str = "MikasaTidyNote";

#[derive(Debug, Default)]
pub(super) struct Footnotes {
    labels: Vec<String>,
    /// Each definition's label and its text, unindented.
    definitions: Vec<(String, String)>,
}

/// Splits `source` into its text, with references replaced by tokens, and its footnotes.
pub(super) fn split(source: &str) -> (String, Footnotes) {
    let mut notes = Footnotes::default();
    let mut body = String::new();
    let mut open: Option<(String, String)> = None;
    for line in source.lines() {
        if let Some((label, text)) = definition(line) {
            notes.definitions.extend(open.take());
            open = Some((label.into(), format!("{text}\n")));
            continue;
        }
        if let Some((_, text)) = open.as_mut() {
            let indented = line.strip_prefix("    ").or(line.strip_prefix('\t'));
            if let Some(line) = indented.or(line.trim().is_empty().then_some("")) {
                text.push_str(line);
                text.push('\n');
                continue;
            }
            notes.definitions.extend(open.take());
        }
        body.push_str(line);
        body.push('\n');
    }
    notes.definitions.extend(open);
    for index in 0..notes.definitions.len() {
        let text = mark(&mut notes.labels, &notes.definitions[index].1);
        notes.definitions[index].1 = text;
    }
    let body = mark(&mut notes.labels, &body);
    (body, notes)
}

impl Footnotes {
    /// Puts the references back into cleaned `body` and appends the definitions, cleaned by `clean`.
    pub(super) fn restore(&self, body: &str, clean: impl Fn(&str) -> String) -> String {
        let mut out = self.unmark(body);
        for (label, text) in &self.definitions {
            let text = self.unmark(&clean(text));
            out.push_str(&format!("\n\n[^{label}]:"));
            for (index, line) in text.lines().enumerate() {
                match (index, line.is_empty()) {
                    (0, _) => out.push(' '),
                    (_, true) => out.push('\n'),
                    (_, false) => out.push_str("\n    "),
                }
                out.push_str(line);
            }
        }
        out
    }

    fn unmark(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for (index, label) in self.labels.iter().enumerate() {
            text = text.replace(&token(index), &format!("[^{label}]"));
        }
        text
    }
}

/// Replaces every `[^label]` in `text` with its label's token, adding new labels to `labels`.
fn mark(labels: &mut Vec<String>, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("[^") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(label) = after
            .find(']')
            .map(|end| &after[..end])
            .filter(|l| is_label(l))
        else {
            out.push_str("[^");
            rest = after;
            continue;
        };
        let index = match labels.iter().position(|known| known == label) {
            Some(index) => index,
            None => {
                labels.push(label.into());
                labels.len() - 1
            }
        };
        out.push_str(&token(index));
        rest = &after[label.len() + 1..];
    }
    out.push_str(rest);
    out
}

/// The label and first-line text of a `[^label]: text` definition line.
fn definition(line: &str) -> Option<(&str, &str)> {
    let (label, text) = line.strip_prefix("[^")?.split_once("]:")?;
    is_label(label).then(|| (label, text.trim_start()))
}

fn is_label(label: &str) -> bool {
    !label.is_empty() && !label.contains(|c: char| c.is_whitespace() || c == '[' || c == ']')
}

fn token(index: usize) -> String {
    format!("{TOKEN}{index}x")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_become_tokens_and_definitions_are_set_aside() {
        let (body, notes) =
            split("A[^n] b[^2] a[^n] [^no label]\n\n[^n]: One\n    more\n\nTail\n[^2]: Two\n");
        assert_eq!(
            body,
            "AMikasaTidyNote0x bMikasaTidyNote1x aMikasaTidyNote0x [^no label]\n\nTail\n"
        );
        let definitions = [("n", "One\nmore\n\n"), ("2", "Two\n")];
        let definitions = definitions.map(|(label, text)| (label.to_owned(), text.to_owned()));
        assert_eq!(notes.definitions, definitions);
    }

    #[test]
    fn restore_puts_references_and_indented_definitions_back() {
        let (body, notes) = split("A[^1]\n\n[^1]: One[^1]\n\n    Two\n");
        assert_eq!(
            notes.restore(body.trim(), |text| text.trim().to_owned()),
            "A[^1]\n\n[^1]: One[^1]\n\n    Two"
        );
    }
}
