use super::os_args;
use crate::image::options::field;
use mikasa_core::errors::OpError;
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues, VisibleIf};
use std::ffi::OsString;

const WIDTH: &str = "gifWidth";
const FPS: &str = "gifFps";
const PART: &str = "gifPart";
const START: &str = "gifStart";
const END: &str = "gifEnd";
const DEFAULT_WIDTH: f64 = 480.0;
const DEFAULT_FPS: f64 = 15.0;
const DEFAULT_END: f64 = 5.0;

/// How a video becomes an animated GIF, read from the job's options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gif {
    width: u32,
    fps: u32,
    /// Start and end in seconds, when only part of the video is used.
    part: Option<(f64, f64)>,
}

impl Gif {
    pub fn from_options(options: &OptionValues) -> Result<Self, OpError> {
        let number = |key, default| options.number(key).unwrap_or(default);
        let part = (options.flag(PART) == Some(true))
            .then(|| (number(START, 0.0), number(END, DEFAULT_END)));
        if let Some((start, end)) = part
            && end <= start
        {
            return Err(OpError::InvalidOptions(
                "The end time must be later than the start time.".into(),
            ));
        }
        Ok(Self {
            width: number(WIDTH, DEFAULT_WIDTH) as u32,
            fps: number(FPS, DEFAULT_FPS) as u32,
            part,
        })
    }

    /// Seeks to the chosen part; these go before `-i`.
    pub fn input_args(&self) -> Vec<OsString> {
        match self.part {
            Some((start, end)) => {
                os_args(&["-ss", &start.to_string(), "-t", &(end - start).to_string()])
            }
            None => Vec::new(),
        }
    }

    /// Scales to the width without enlarging and builds a palette from the clip for better colors.
    pub fn output_args(&self) -> Vec<OsString> {
        let filter = format!(
            "fps={},scale='min(iw,{})':-1:flags=lanczos,split[frames][copy];[copy]palettegen[palette];[frames][palette]paletteuse",
            self.fps, self.width
        );
        os_args(&["-vf", &filter, "-an", "-f", "gif"])
    }

    /// Seconds the GIF lasts, given the source's duration, for progress.
    pub fn duration(&self, source: Option<f64>) -> Option<f64> {
        match self.part {
            Some((start, end)) => Some(source.map_or(end, |seconds| seconds.min(end)) - start),
            None => source,
        }
    }
}

pub fn fields() -> Vec<OptionField> {
    let number = |min, max, step, unit: &str| OptionKind::Number {
        min: Some(min),
        max,
        step,
        unit: Some(unit.into()),
    };
    let shown_with_part = |mut field: OptionField| {
        field.visible_if = Some(VisibleIf {
            key: PART.into(),
            equals: OptionValue::Bool(true),
        });
        field
    };
    vec![
        field(
            WIDTH,
            "Width",
            number(16.0, Some(3840.0), 1.0, "px"),
            Some(OptionValue::Number(DEFAULT_WIDTH)),
        ),
        field(
            FPS,
            "Frame rate",
            number(1.0, Some(50.0), 1.0, "fps"),
            Some(OptionValue::Number(DEFAULT_FPS)),
        ),
        field(
            PART,
            "Only part of the video",
            OptionKind::Toggle,
            Some(OptionValue::Bool(false)),
        ),
        shown_with_part(field(
            START,
            "Start",
            number(0.0, None, 0.1, "s"),
            Some(OptionValue::Number(0.0)),
        )),
        shown_with_part(field(
            END,
            "End",
            number(0.0, None, 0.1, "s"),
            Some(OptionValue::Number(DEFAULT_END)),
        )),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(start: f64, end: f64) -> OptionValues {
        let mut options = OptionValues::default();
        options.insert(PART, OptionValue::Bool(true));
        options.insert(START, OptionValue::Number(start));
        options.insert(END, OptionValue::Number(end));
        options
    }

    fn joined(args: Vec<OsString>) -> String {
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        args.join(" ")
    }

    #[test]
    fn defaults_use_the_whole_video_at_480_pixels_and_15_fps() {
        let gif = Gif::from_options(&OptionValues::default()).unwrap();
        assert!(gif.input_args().is_empty());
        assert!(joined(gif.output_args()).contains("fps=15,scale='min(iw,480)':-1"));
        assert_eq!(gif.duration(Some(8.0)), Some(8.0));
    }

    #[test]
    fn a_part_seeks_and_limits_the_length() {
        let gif = Gif::from_options(&part(1.5, 4.0)).unwrap();
        assert_eq!(joined(gif.input_args()), "-ss 1.5 -t 2.5");
        assert_eq!(gif.duration(Some(3.0)), Some(1.5));
        assert_eq!(gif.duration(None), Some(2.5));
    }

    #[test]
    fn the_end_must_follow_the_start() {
        let error = Gif::from_options(&part(4.0, 4.0)).unwrap_err();
        assert!(matches!(error, OpError::InvalidOptions(_)));
    }

    #[test]
    fn start_and_end_show_only_for_a_part() {
        let fields = fields();
        let hidden: Vec<_> = fields
            .iter()
            .filter(|field| field.visible_if.is_some())
            .map(|field| field.key.as_str())
            .collect();
        assert_eq!(hidden, [START, END]);
    }
}
