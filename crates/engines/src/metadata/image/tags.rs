//! Names, groups and readable values for EXIF tags.
use little_exif::endian::Endian;
use little_exif::exif_tag::ExifTag;
use little_exif::exif_tag_format::ExifTagFormat;
use little_exif::ifd::ExifTagGroup;

type Show = fn(&[u8], bool) -> Option<String>;

/// Longer arrays are lookup tables, not something a person reads.
const MAX_VALUES: usize = 16;
const OFFSETS: [u16; 7] = [0x0111, 0x0117, 0x0201, 0x0202, 0x8769, 0x8825, 0xa005];
const XP_NAMES: [(u16, &str); 5] = [
    (0x9c9b, "Title"),
    (0x9c9c, "Comment"),
    (0x9c9d, "Author"),
    (0x9c9e, "Keywords"),
    (0x9c9f, "Subject"),
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Description,
    Author,
    Dates,
    Camera,
    Location,
    Software,
    Image,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Description => "Description",
            Group::Author => "Author",
            Group::Dates => "Dates",
            Group::Camera => "Camera",
            Group::Location => "Location",
            Group::Software => "Software",
            Group::Image => "Image",
        }
    }

    fn of(hex: u16, ifd: ExifTagGroup) -> Self {
        match (ifd, hex) {
            (ExifTagGroup::GPS, _) => Group::Location,
            (_, 0x010e | 0x9286 | 0x9c9b | 0x9c9c | 0x9c9e | 0x9c9f) => Group::Description,
            (_, 0x013b | 0x8298 | 0xa430 | 0x9c9d) => Group::Author,
            (_, 0x0132 | 0x9003 | 0x9004 | 0x9010..=0x9012 | 0x9290..=0x9292) => Group::Dates,
            (_, 0x0131) => Group::Software,
            (ExifTagGroup::EXIF, _) | (_, 0x010f | 0x0110) => Group::Camera,
            _ => Group::Image,
        }
    }
}

/// The group, name and value of `tag`, or `None` for structure and binary tags.
pub fn row(tag: &ExifTag, ifd: ExifTagGroup, endian: &Endian) -> Option<(Group, String, String)> {
    let hex = tag.as_u16();
    if OFFSETS.contains(&hex) {
        return None;
    }
    let bytes = tag.value_as_u8_vec(endian);
    let xp_name = XP_NAMES
        .iter()
        .find(|(id, _)| *id == hex)
        .map(|(_, name)| *name);
    let value = if xp_name.is_some() {
        utf16(&bytes, false)
    } else {
        value(tag.format(), &bytes, matches!(endian, Endian::Big))
    }?;
    let name = match xp_name {
        Some(name) => name.to_string(),
        None if tag.is_unknown() => format!("Tag 0x{hex:04x}"),
        None => words(format!("{tag:?}").split('(').next().unwrap_or_default()),
    };
    Some((Group::of(hex, ifd), name, value))
}

fn value(format: ExifTagFormat, bytes: &[u8], big: bool) -> Option<String> {
    let (size, show): (usize, Show) = match format {
        ExifTagFormat::STRING => return text(bytes),
        ExifTagFormat::UNDEF => return undefined(bytes, big),
        ExifTagFormat::INT8U | ExifTagFormat::INT16U | ExifTagFormat::INT32U => {
            (width(format), |chunk, big| {
                Some(unsigned(chunk, big).to_string())
            })
        }
        ExifTagFormat::INT8S | ExifTagFormat::INT16S | ExifTagFormat::INT32S => {
            (width(format), |chunk, big| {
                Some(signed(chunk, big).to_string())
            })
        }
        ExifTagFormat::RATIONAL64U => (8, |chunk, big| {
            ratio(
                unsigned(&chunk[..4], big) as f64,
                unsigned(&chunk[4..], big) as f64,
            )
        }),
        ExifTagFormat::RATIONAL64S => (8, |chunk, big| {
            ratio(
                signed(&chunk[..4], big) as f64,
                signed(&chunk[4..], big) as f64,
            )
        }),
        ExifTagFormat::FLOAT => (4, |chunk, big| {
            Some(decimal(f64::from(f32::from_bits(
                unsigned(chunk, big) as u32
            ))))
        }),
        ExifTagFormat::DOUBLE => (8, |chunk, big| {
            Some(decimal(f64::from_bits(unsigned(chunk, big))))
        }),
    };
    let values: Option<Vec<String>> = bytes.chunks_exact(size).map(|c| show(c, big)).collect();
    values
        .filter(|values| !values.is_empty() && values.len() <= MAX_VALUES)
        .map(|values| values.join(", "))
}

fn width(format: ExifTagFormat) -> usize {
    match format {
        ExifTagFormat::INT8U | ExifTagFormat::INT8S => 1,
        ExifTagFormat::INT16U | ExifTagFormat::INT16S => 2,
        _ => 4,
    }
}

fn text(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!text.is_empty()).then(|| text.to_string())
}

/// UNDEFINED values that hold text, such as the EXIF version or a user comment; binary ones are skipped.
fn undefined(bytes: &[u8], big: bool) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(b"UNICODE\0") {
        return utf16(rest, big);
    }
    let rest = bytes
        .strip_prefix(b"ASCII\0\0\0")
        .or_else(|| bytes.strip_prefix(&[0; 8]))
        .unwrap_or(bytes);
    let readable = rest
        .iter()
        .all(|b| *b == 0 || b.is_ascii_graphic() || *b == b' ');
    readable.then(|| text(rest)).flatten()
}

fn utf16(bytes: &[u8], big: bool) -> Option<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| unsigned(pair, big) as u16)
        .collect();
    text(String::from_utf16_lossy(&units).as_bytes())
}

fn unsigned(chunk: &[u8], big: bool) -> u64 {
    let add = |value: u64, byte: &u8| value << 8 | u64::from(*byte);
    if big {
        chunk.iter().fold(0, add)
    } else {
        chunk.iter().rev().fold(0, add)
    }
}

fn signed(chunk: &[u8], big: bool) -> i64 {
    let unused = 64 - 8 * chunk.len() as u32;
    ((unsigned(chunk, big) << unused) as i64) >> unused
}

/// `1/250` for exposure-style fractions, otherwise a short decimal.
fn ratio(numerator: f64, denominator: f64) -> Option<String> {
    if denominator == 0.0 {
        return None;
    }
    if numerator == 1.0 && denominator > 1.0 {
        return Some(format!("1/{denominator}"));
    }
    Some(decimal(numerator / denominator))
}

fn decimal(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `DateTimeOriginal` → `Date Time Original`, `GPSLatitude` → `GPS Latitude`.
fn words(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut spaced = String::with_capacity(name.len() + 4);
    for (index, &current) in chars.iter().enumerate() {
        if let Some(&previous) = index.checked_sub(1).and_then(|i| chars.get(i)) {
            let next_is_lower = chars.get(index + 1).is_some_and(|c| c.is_lowercase());
            let starts_word = current.is_uppercase()
                && (previous.is_lowercase()
                    || previous.is_ascii_digit()
                    || (previous.is_uppercase() && next_is_lower));
            if starts_word || (current.is_ascii_digit() && previous.is_alphabetic()) {
                spaced.push(' ');
            }
        }
        spaced.push(current);
    }
    spaced
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_split_into_words() {
        assert_eq!(words("DateTimeOriginal"), "Date Time Original");
        assert_eq!(words("GPSLatitudeRef"), "GPS Latitude Ref");
        assert_eq!(
            words("FocalLengthIn35mmFormat"),
            "Focal Length In 35mm Format"
        );
        assert_eq!(words("ISO"), "ISO");
    }

    #[test]
    fn values_read_in_either_byte_order() {
        let rational = [0, 0, 0, 28, 0, 0, 0, 10];
        assert_eq!(
            value(ExifTagFormat::RATIONAL64U, &rational, true).as_deref(),
            Some("2.8")
        );
        let exposure = [1, 0, 0, 0, 250, 0, 0, 0];
        assert_eq!(
            value(ExifTagFormat::RATIONAL64U, &exposure, false).as_deref(),
            Some("1/250")
        );
        let shorts = [0x00, 0x01, 0xff, 0xff];
        assert_eq!(
            value(ExifTagFormat::INT16S, &shorts, true).as_deref(),
            Some("1, -1")
        );
        assert_eq!(
            value(ExifTagFormat::STRING, b"Canon\0", true).as_deref(),
            Some("Canon")
        );
        assert_eq!(undefined(b"0232", false).as_deref(), Some("0232"));
        assert_eq!(undefined(b"ASCII\0\0\0hi", false).as_deref(), Some("hi"));
        assert_eq!(undefined(&[0x01, 0x9f], false), None);
    }
}
