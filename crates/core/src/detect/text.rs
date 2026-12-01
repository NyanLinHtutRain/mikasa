use crate::catalog::Format;

/// Text formats are told apart by their opening lines; plain text falls back to the extension.
pub(super) fn classify(header: &[u8], claimed: Option<Format>) -> Option<Format> {
    let Some(text) = decode(header) else {
        return legacy_table(header, claimed);
    };
    let start = text.trim_start();
    let lower = start.to_ascii_lowercase();
    if lower.starts_with("{\\rtf") {
        return Some(Format::Rtf);
    }
    if start.starts_with("WEBVTT") {
        return Some(Format::Vtt);
    }
    if lower.starts_with("[script info]") {
        return Some(Format::Ass);
    }
    if is_srt(start) {
        return Some(Format::Srt);
    }
    match root_element(&lower) {
        Some("svg" | "svg:svg") => return Some(Format::Svg),
        Some("html") => return Some(Format::Html),
        _ => {}
    }
    Some(match claimed {
        Some(format @ (Format::Markdown | Format::Csv | Format::Tsv)) => format,
        _ => Format::Txt,
    })
}

/// CSV and TSV files may be in a legacy encoding such as Windows-1252; the converter decodes them.
fn legacy_table(header: &[u8], claimed: Option<Format>) -> Option<Format> {
    let table = claimed.filter(|format| matches!(format, Format::Csv | Format::Tsv))?;
    let binary = header
        .iter()
        .any(|byte| byte.is_ascii_control() && !matches!(byte, b'\t' | b'\n' | b'\r' | 0x0C));
    (!binary).then_some(table)
}

fn decode(header: &[u8]) -> Option<String> {
    let text = match header {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes)?,
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes)?,
        _ => {
            let bytes = header.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(header);
            match std::str::from_utf8(bytes) {
                Ok(text) => text.to_string(),
                // The header may end in the middle of a character.
                Err(e) if e.error_len().is_none() => {
                    String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned()
                }
                Err(_) => return None,
            }
        }
    };
    let binary = text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0C'));
    (!binary).then_some(text)
}

fn utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> Option<String> {
    let mut units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| read(pair))
        .collect();
    // The header may end between the two halves of a surrogate pair.
    if units.last().is_some_and(|u| (0xD800..0xDC00).contains(u)) {
        units.pop();
    }
    String::from_utf16(&units).ok()
}

fn is_srt(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim);
    let index = lines.next().unwrap_or_default();
    let timing = lines.next().unwrap_or_default().as_bytes();
    let is_time = timing.len() >= 12
        && timing[..12].iter().enumerate().all(|(i, b)| match i {
            2 | 5 => *b == b':',
            8 => *b == b',',
            _ => b.is_ascii_digit(),
        });
    !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()) && is_time
}

/// Name of the first element, after any XML declaration, comments and doctype.
fn root_element(mut text: &str) -> Option<&str> {
    loop {
        text = text.trim_start();
        if text.starts_with("<!doctype html") {
            return Some("html");
        }
        let close = if text.starts_with("<?") {
            "?>"
        } else if text.starts_with("<!--") {
            "-->"
        } else if text.starts_with("<!") {
            ">"
        } else {
            break;
        };
        text = &text[text.find(close)? + close.len()..];
    }
    let tag = text.strip_prefix('<')?;
    let end = tag.find(|c: char| !(c.is_ascii_alphanumeric() || c == ':'))?;
    Some(&tag[..end])
}
