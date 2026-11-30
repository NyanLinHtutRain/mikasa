use serde::{Deserialize, Serialize};
use specta::Type;

use super::invalid_spec;
use crate::errors::OpError;
use crate::operations::OptionValue;

/// What the media editor asks for, in seconds from the start of the file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaRanges {
    pub ranges: Vec<TimeRange>,
    pub points: Vec<f64>,
    /// The player's position when the editor saved, for tools that take the current frame.
    pub current: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TimeRange {
    pub start: f64,
    pub end: f64,
}

impl MediaRanges {
    pub const MARKS_MAX: usize = 1000;

    /// Reads the spec from an option value and checks it against a file `duration` seconds long.
    pub fn parse(value: Option<&OptionValue>, duration: f64) -> Result<Self, OpError> {
        let Some(OptionValue::Edit(value)) = value else {
            return Err(invalid_spec());
        };
        let edit: Self = serde_json::from_value(value.clone()).map_err(|_| invalid_spec())?;
        let inside = |time: f64| (0.0..=duration).contains(&time);
        let ranges = edit
            .ranges
            .iter()
            .all(|range| inside(range.start) && inside(range.end) && range.start < range.end);
        if !ranges {
            return Err(OpError::InvalidOptions(
                "A marked range is outside the file or ends before it starts. Mark it again."
                    .into(),
            ));
        }
        let valid = edit.ranges.len() <= Self::MARKS_MAX
            && edit.points.len() <= Self::MARKS_MAX
            && edit.points.iter().copied().all(inside)
            && inside(edit.current);
        if !valid {
            return Err(invalid_spec());
        }
        Ok(edit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn parse(value: Value) -> Result<MediaRanges, OpError> {
        MediaRanges::parse(Some(&OptionValue::Edit(value)), 10.0)
    }

    #[test]
    fn reads_ranges_points_and_the_current_time() {
        let value = json!({
            "ranges": [{ "start": 1.5, "end": 3 }, { "start": 0, "end": 10 }],
            "points": [2, 9.25],
            "current": 4.5,
        });
        let edit = parse(value).unwrap();
        assert_eq!(
            edit.ranges[0],
            TimeRange {
                start: 1.5,
                end: 3.0
            }
        );
        assert_eq!(edit.points, [2.0, 9.25]);
        assert_eq!(edit.current, 4.5);
        assert_eq!(parse(json!({})).unwrap(), MediaRanges::default());
    }

    #[test]
    fn rejects_ranges_outside_the_file_or_backwards() {
        for range in [
            json!({ "start": 3, "end": 2 }),
            json!({ "start": 2, "end": 2 }),
            json!({ "start": -1, "end": 2 }),
            json!({ "start": 2, "end": 10.5 }),
        ] {
            let result = parse(json!({ "ranges": [range] }));
            assert!(matches!(result, Err(OpError::InvalidOptions(_))), "{range}");
        }
    }

    #[test]
    fn rejects_points_and_times_off_the_timeline_and_malformed_specs() {
        assert!(MediaRanges::parse(None, 10.0).is_err());
        for value in [
            json!({ "points": [11] }),
            json!({ "points": [-0.5] }),
            json!({ "current": 12 }),
            json!({ "ranges": [{ "start": 1 }] }),
            json!({ "points": "all" }),
        ] {
            assert!(parse(value.clone()).is_err(), "{value}");
        }
    }
}
