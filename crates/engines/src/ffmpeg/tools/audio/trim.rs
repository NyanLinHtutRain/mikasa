use super::Edit;
use crate::ffmpeg::tools::trim::kept;
use crate::image::options::field;
use mikasa_core::edit::MediaRanges;
use mikasa_core::errors::OpError;
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues};

const FADE_IN: &str = "fadeIn";
const FADE_OUT: &str = "fadeOut";
const FADE_MAX: f64 = 60.0;

pub(super) fn fields() -> Vec<OptionField> {
    let fade = |key, label| {
        let kind = OptionKind::Number {
            min: Some(0.0),
            max: Some(FADE_MAX),
            step: 0.1,
            unit: Some("s".into()),
        };
        field(key, label, kind, Some(OptionValue::Number(0.0)))
    };
    vec![fade(FADE_IN, "Fade in"), fade(FADE_OUT, "Fade out")]
}

/// Keeps the one marked range, fading in at its start and out at its end.
pub(super) fn edit(marks: &MediaRanges, options: &OptionValues) -> Result<Edit, OpError> {
    let range = kept(&marks.ranges)?;
    let length = range.end - range.start;
    let fade_in = options.number(FADE_IN).unwrap_or(0.0);
    let fade_out = options.number(FADE_OUT).unwrap_or(0.0);
    if fade_in + fade_out > length {
        return Err(OpError::InvalidOptions(
            "The fades are longer than the part you kept. Make them shorter.".into(),
        ));
    }
    let mut filters = Vec::new();
    if fade_in > 0.0 {
        filters.push(format!("afade=t=in:st=0:d={fade_in}"));
    }
    if fade_out > 0.0 {
        let start = length - fade_out;
        filters.push(format!("afade=t=out:st={start}:d={fade_out}"));
    }
    Ok(Edit {
        filter: filters.join(","),
        part: Some(range),
        speed: 1.0,
        suffix: "trimmed",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mikasa_core::edit::TimeRange;

    fn trim(fade_in: f64, fade_out: f64) -> Result<Edit, OpError> {
        let marks = MediaRanges {
            ranges: vec![TimeRange {
                start: 2.0,
                end: 6.0,
            }],
            ..MediaRanges::default()
        };
        let mut options = OptionValues::default();
        options.insert(FADE_IN, OptionValue::Number(fade_in));
        options.insert(FADE_OUT, OptionValue::Number(fade_out));
        edit(&marks, &options)
    }

    #[test]
    fn fades_are_timed_from_the_start_of_the_kept_part() {
        let edit = trim(1.0, 0.5).unwrap();
        assert_eq!(edit.filter, "afade=t=in:st=0:d=1,afade=t=out:st=3.5:d=0.5");
        assert_eq!(edit.part.map(|part| part.start), Some(2.0));
        assert_eq!(trim(0.0, 0.0).unwrap().filter, "");
    }

    #[test]
    fn fades_must_fit_in_the_kept_part() {
        assert!(trim(2.0, 2.0).is_ok());
        assert!(matches!(trim(3.0, 1.5), Err(OpError::InvalidOptions(_))));
    }
}
