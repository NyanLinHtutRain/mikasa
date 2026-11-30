use super::Edit;
use crate::image::options::select;
use mikasa_core::edit::{MediaRanges, TimeRange};
use mikasa_core::errors::OpError;
use mikasa_core::operations::{OptionField, OptionValues};

const WITH: &str = "bleepWith";
const SILENCE: &str = "silence";
/// A 1 kHz tone at half of full scale.
const BEEP: &str = "0.5*sin(2*PI*1000*t)";

pub(super) fn fields() -> Vec<OptionField> {
    let choices = [("beep", "A beep"), (SILENCE, "Silence")];
    vec![select(WITH, "Replace with", &choices, "beep")]
}

/// Mutes the marked ranges and, unless silence is chosen, plays a beep over them.
pub(super) fn edit(marks: &MediaRanges, options: &OptionValues) -> Result<Edit, OpError> {
    let ranges = merged(&marks.ranges);
    if ranges.is_empty() {
        return Err(OpError::InvalidOptions(
            "Mark the parts to bleep: press I where each starts and O where it ends.".into(),
        ));
    }
    let marked = ranges
        .iter()
        .map(|range| format!("between(t,{},{})", range.start, range.end))
        .collect::<Vec<_>>()
        .join("+");
    let mute = format!("volume=0:enable='{marked}'");
    let filter = if options.text(WITH) == Some(SILENCE) {
        mute
    } else {
        format!(
            "{mute}[muted];aevalsrc='{BEEP}*({marked})'[beep];[muted][beep]amix=inputs=2:duration=first:normalize=0"
        )
    };
    Ok(Edit {
        filter,
        part: None,
        speed: 1.0,
        suffix: "bleeped",
    })
}

/// The ranges in time order with overlaps joined, so no time is beeped twice.
fn merged(ranges: &[TimeRange]) -> Vec<TimeRange> {
    let mut sorted = ranges.to_vec();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut merged: Vec<TimeRange> = Vec::with_capacity(sorted.len());
    for range in sorted {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use mikasa_core::operations::OptionValue;

    fn range(start: f64, end: f64) -> TimeRange {
        TimeRange { start, end }
    }

    fn bleep(with: &str, ranges: Vec<TimeRange>) -> Result<Edit, OpError> {
        let marks = MediaRanges {
            ranges,
            ..MediaRanges::default()
        };
        let mut options = OptionValues::default();
        options.insert(WITH, OptionValue::Text(with.into()));
        edit(&marks, &options)
    }

    #[test]
    fn overlapping_ranges_are_joined() {
        let ranges = [range(5.0, 6.0), range(1.0, 2.0), range(1.5, 3.0)];
        assert_eq!(merged(&ranges), [range(1.0, 3.0), range(5.0, 6.0)]);
    }

    #[test]
    fn silence_mutes_and_beep_adds_a_tone_over_the_ranges() {
        let ranges = vec![range(1.0, 2.0), range(3.0, 3.5)];
        let silence = bleep(SILENCE, ranges.clone()).unwrap();
        assert_eq!(
            silence.filter,
            "volume=0:enable='between(t,1,2)+between(t,3,3.5)'"
        );
        let beep = bleep("beep", ranges).unwrap().filter;
        assert!(beep.starts_with(&silence.filter), "{beep}");
        assert!(beep.contains("aevalsrc='0.5*sin(2*PI*1000*t)*(between(t,1,2)+between(t,3,3.5))'"));
        assert!(matches!(
            bleep("beep", Vec::new()),
            Err(OpError::InvalidOptions(_))
        ));
    }
}
