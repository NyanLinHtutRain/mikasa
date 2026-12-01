use mikasa_core::errors::OpError;
use mikasa_core::operations::OptionValues;

pub const TITLE: &str = "title";
pub const AUTHOR: &str = "author";
const DATE: &str = "date";
pub const DESCRIPTION: &str = "description";
pub const KEYWORDS: &str = "keywords";
const COPYRIGHT: &str = "copyright";
pub const REMOVE_GPS: &str = "removeGps";
pub const TEXT_FIELDS: [(&str, &str); 6] = [
    (TITLE, "Title"),
    (AUTHOR, "Author"),
    (DATE, "Date (YYYY-MM-DD HH:MM)"),
    (DESCRIPTION, "Description"),
    (KEYWORDS, "Keywords"),
    (COPYRIGHT, "Copyright"),
];

/// The fields an edit sets; `None` leaves a field as it is.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    pub title: Option<String>,
    pub author: Option<String>,
    pub date: Option<Date>,
    pub description: Option<String>,
    pub keywords: Option<String>,
    pub copyright: Option<String>,
    pub remove_gps: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Changes {
    pub fn new(options: &OptionValues) -> Result<Self, OpError> {
        let text = |key| {
            options
                .text(key)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(String::from)
        };
        let date =
            match text(DATE) {
                Some(date) => Some(Date::parse(&date).ok_or_else(|| {
                    invalid("Date must look like 2024-05-31 or 2024-05-31 14:30.")
                })?),
                None => None,
            };
        let changes = Self {
            title: text(TITLE),
            author: text(AUTHOR),
            date,
            description: text(DESCRIPTION),
            keywords: text(KEYWORDS),
            copyright: text(COPYRIGHT),
            remove_gps: options.flag(REMOVE_GPS) == Some(true),
        };
        if changes == Self::default() {
            return Err(invalid(
                "Fill in at least one field or turn on Remove GPS location.",
            ));
        }
        Ok(changes)
    }
}

impl Date {
    /// Reads `2024-05-31`, `2024-05-31 14:30` or `2024-05-31 14:30:15`; `:` and `T` also work as separators.
    fn parse(text: &str) -> Option<Self> {
        let (day, time) = text
            .split_once([' ', 'T'])
            .map_or((text, None), |(day, time)| (day, Some(time.trim())));
        let day: Vec<u32> = numbers(day, &['-', ':'])?;
        let time: Vec<u32> = time.map_or(Some(Vec::new()), |time| numbers(time, &[':']))?;
        let [year, month, day] = day[..] else {
            return None;
        };
        let (hour, minute, second) = match time[..] {
            [] => (0, 0, 0),
            [hour, minute] => (hour, minute, 0),
            [hour, minute, second] => (hour, minute, second),
            _ => return None,
        };
        let valid = (1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=31).contains(&day)
            && hour < 24
            && minute < 60
            && second < 60;
        valid.then_some(Self {
            year: year as u16,
            month: month as u8,
            day: day as u8,
            hour: hour as u8,
            minute: minute as u8,
            second: second as u8,
        })
    }
}

fn numbers(text: &str, separators: &[char]) -> Option<Vec<u32>> {
    text.split(separators)
        .map(|part| {
            let digits =
                !part.is_empty() && part.len() <= 4 && part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        })
        .collect()
}

fn invalid(message: &str) -> OpError {
    OpError::InvalidOptions(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mikasa_core::operations::OptionValue;

    fn date(text: &str) -> Option<Date> {
        Date::parse(text)
    }

    #[test]
    fn dates_parse_with_or_without_a_time() {
        let day = Date {
            year: 2024,
            month: 5,
            day: 31,
            hour: 0,
            minute: 0,
            second: 0,
        };
        assert_eq!(date("2024-05-31"), Some(day));
        assert_eq!(
            date("2024:05:31 14:30:15"),
            Some(Date {
                hour: 14,
                minute: 30,
                second: 15,
                ..day
            })
        );
        assert_eq!(date("2024-05-31T14:30").map(|d| d.minute), Some(30));
        for wrong in [
            "2024-13-01",
            "2024-05",
            "31.05.2024",
            "2024-05-31 25:00",
            "soon",
        ] {
            assert_eq!(date(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn empty_fields_are_left_alone() {
        let mut options = OptionValues::default();
        options.insert(TITLE, OptionValue::Text("  ".into()));
        assert!(matches!(
            Changes::new(&options),
            Err(OpError::InvalidOptions(_))
        ));
        options.insert(AUTHOR, OptionValue::Text(" Ada ".into()));
        let changes = Changes::new(&options).unwrap();
        assert_eq!(changes.title, None);
        assert_eq!(changes.author.as_deref(), Some("Ada"));
    }

    #[test]
    fn a_wrong_date_is_a_plain_error() {
        let mut options = OptionValues::default();
        options.insert(DATE, OptionValue::Text("yesterday".into()));
        assert!(matches!(
            Changes::new(&options),
            Err(OpError::InvalidOptions(message)) if message.starts_with("Date must")
        ));
    }
}
