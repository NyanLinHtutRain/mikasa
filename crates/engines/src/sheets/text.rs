//! CSV and TSV: delimiter and encoding detection on read, UTF-8 on write.
use super::{Cell, Sheet, date, failed};
use crate::image::options::select;
use crate::libreoffice;
use encoding_rs::{Encoding, WINDOWS_1252};
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::operations::{OptionField, OptionValues};
use std::borrow::Cow;
use std::path::Path;

const AUTO: &str = "auto";
const DELIMITERS: [(&str, &str, u8); 4] = [
    ("comma", "Comma", b','),
    ("semicolon", "Semicolon", b';'),
    ("tab", "Tab", b'\t'),
    ("pipe", "Pipe", b'|'),
];
/// Values are encoding_rs labels.
const ENCODINGS: [(&str, &str); 10] = [
    ("utf-8", "UTF-8"),
    ("utf-16le", "UTF-16 LE"),
    ("utf-16be", "UTF-16 BE"),
    ("windows-1252", "Western (Windows-1252)"),
    ("windows-1250", "Central European (Windows-1250)"),
    ("windows-1251", "Cyrillic (Windows-1251)"),
    ("shift_jis", "Japanese (Shift JIS)"),
    ("gbk", "Chinese Simplified (GBK)"),
    ("big5", "Chinese Traditional (Big5)"),
    ("euc-kr", "Korean (EUC-KR)"),
];
/// Excel keeps 15 significant digits, so longer digit runs such as IDs stay text.
const MAX_DIGITS: usize = 15;

pub(super) fn options() -> Vec<OptionField> {
    let auto = (AUTO, "Auto-detect");
    let delimiters: Vec<(&str, &str)> = std::iter::once(auto)
        .chain(DELIMITERS.iter().map(|(value, label, _)| (*value, *label)))
        .collect();
    let encodings: Vec<(&str, &str)> = std::iter::once(auto).chain(ENCODINGS).collect();
    vec![
        select("delimiter", "Delimiter", &delimiters, AUTO),
        select("encoding", "Encoding", &encodings, AUTO),
    ]
}

/// One sheet named `Sheet1`; TSV is always tab separated.
pub(super) fn read(
    input: &Path,
    from: Format,
    options: &OptionValues,
    typed: bool,
) -> Result<Vec<Sheet>, OpError> {
    let bytes = std::fs::read(input)?;
    let text = decode(&bytes, options.text("encoding").unwrap_or(AUTO));
    let delimiter = match (from, options.text("delimiter")) {
        (Format::Tsv, _) => b'\t',
        (_, Some(choice)) if choice != AUTO => DELIMITERS
            .iter()
            .find(|(value, ..)| *value == choice)
            .map_or(b',', |(.., byte)| *byte),
        _ => sniff(&text),
    };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(failed)?;
        let cell = |field: &str| if typed { infer(field) } else { plain(field) };
        rows.push(record.iter().map(cell).collect());
    }
    Ok(vec![Sheet {
        name: "Sheet1".into(),
        rows,
    }])
}

pub(super) fn write(sheet: &Sheet, delimiter: u8, path: &Path) -> Result<(), OpError> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_path(path)
        .map_err(failed)?;
    for row in &sheet.rows {
        writer
            .write_record(row.iter().map(|cell| cell.text().into_owned()))
            .map_err(failed)?;
    }
    writer.flush()?;
    Ok(())
}

impl Cell {
    pub(super) fn text(&self) -> Cow<'_, str> {
        match self {
            Cell::Empty => Cow::Borrowed(""),
            Cell::Number(value) => Cow::Owned(value.to_string()),
            Cell::Text(text) => Cow::Borrowed(text),
            Cell::Bool(true) => Cow::Borrowed("TRUE"),
            Cell::Bool(false) => Cow::Borrowed("FALSE"),
            Cell::Date(value) if value.time() == chrono::NaiveTime::MIN => {
                Cow::Owned(value.format("%Y-%m-%d").to_string())
            }
            Cell::Date(value) => Cow::Owned(value.format("%Y-%m-%d %H:%M:%S").to_string()),
            Cell::Time(value) => Cow::Owned(value.format("%H:%M:%S").to_string()),
        }
    }
}

/// A byte order mark wins, then valid UTF-8, then Windows-1252.
fn decode<'a>(bytes: &'a [u8], encoding: &str) -> Cow<'a, str> {
    if let Some(chosen) = Encoding::for_label(encoding.as_bytes()) {
        return chosen.decode_with_bom_removal(bytes).0;
    }
    if let Some((found, _)) = Encoding::for_bom(bytes) {
        return found.decode_with_bom_removal(bytes).0;
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => WINDOWS_1252.decode_without_bom_handling(bytes).0,
    }
}

/// The delimiter found the same number of times on each of the first lines, most often first.
fn sniff(text: &str) -> u8 {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(20)
        .collect();
    let candidates = DELIMITERS.iter().rev().filter_map(|(.., byte)| {
        let counts: Vec<usize> = lines.iter().map(|line| count(line, *byte)).collect();
        let first = *counts.first()?;
        let steady = counts.iter().all(|count| *count == first);
        (first > 0).then_some((steady, first, *byte))
    });
    candidates
        .max_by_key(|(steady, first, _)| (*steady, *first))
        .map_or(b',', |(.., byte)| byte)
}

fn count(line: &str, delimiter: u8) -> usize {
    let mut quoted = false;
    line.bytes()
        .filter(|byte| {
            quoted ^= *byte == b'"';
            !quoted && *byte == delimiter
        })
        .count()
}

fn plain(field: &str) -> Cell {
    if field.is_empty() {
        Cell::Empty
    } else {
        Cell::Text(field.to_owned())
    }
}

fn infer(field: &str) -> Cell {
    let digits = field.bytes().filter(u8::is_ascii_digit).count();
    if let Some(value) = libreoffice::number(field).filter(|_| digits <= MAX_DIGITS) {
        Cell::Number(value)
    } else if field.eq_ignore_ascii_case("true") || field.eq_ignore_ascii_case("false") {
        Cell::Bool(field.eq_ignore_ascii_case("true"))
    } else {
        date(field).unwrap_or_else(|| plain(field))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delimiter_is_the_one_used_steadily() {
        assert_eq!(sniff("a,b,c\n1,2,3\n"), b',');
        assert_eq!(sniff("name;price\nTea, green;3,5\nCake;4\n"), b';');
        assert_eq!(sniff("a\tb\n1\t2\n"), b'\t');
        assert_eq!(sniff("a|b|c\n\"x|y\"|2|3\n"), b'|');
        assert_eq!(sniff("single column\n"), b',');
    }

    #[test]
    fn encoding_follows_the_bom_then_utf8_then_windows_1252() {
        assert_eq!(decode("Ümlaut".as_bytes(), AUTO), "Ümlaut");
        assert_eq!(decode(b"\xEF\xBB\xBFa,b", AUTO), "a,b");
        assert_eq!(decode(b"\xFF\xFEa\x00\xE9\x00", AUTO), "aé");
        assert_eq!(decode(b"caf\xE9", AUTO), "café");
        assert_eq!(decode(b"\x82\xA0", "shift_jis"), "あ");
    }

    #[test]
    fn typed_fields_become_numbers_booleans_and_dates() {
        assert_eq!(infer("-12.5"), Cell::Number(-12.5));
        assert_eq!(infer("true"), Cell::Bool(true));
        assert!(matches!(infer("2024-03-15"), Cell::Date(_)));
        for text in ["007", "1234567890123456", "1,5", "Zoë"] {
            assert_eq!(infer(text), Cell::Text(text.into()), "{text}");
        }
        assert_eq!(infer(""), Cell::Empty);
    }
}
