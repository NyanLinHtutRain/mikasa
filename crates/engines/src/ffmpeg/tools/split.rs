use super::cut::{self, Cut};
use super::{Marked, descriptor, is_one_video};
use crate::image::options::{field, select, shown_when};
use async_trait::async_trait;
use mikasa_core::detect::FileInfo;
use mikasa_core::edit::{MediaRanges, TimeRange};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OptionKind, OptionValue, OptionValues,
};
use mikasa_core::output::Naming;

const MODE: &str = "splitBy";
const POINTS: &str = "points";
const EVERY: &str = "every";
const PARTS: &str = "parts";
const SECONDS: &str = "partSeconds";
const COUNT: &str = "partCount";
const DEFAULT_SECONDS: f64 = 60.0;
const PARTS_MAX: usize = 1000;
/// Leftovers this short after the last full part are not worth a file of their own.
const SLACK: f64 = 0.001;

/// Splits one video into numbered parts at marked points, every N seconds or into N equal parts.
pub(super) struct Split {
    descriptor: OperationDescriptor,
}

impl Split {
    pub(super) fn new() -> Self {
        let modes = [
            (POINTS, "Marked points"),
            (EVERY, "Every N seconds"),
            (PARTS, "Equal parts"),
        ];
        let number = |min, max, unit: &str| OptionKind::Number {
            min: Some(min),
            max,
            step: 1.0,
            unit: Some(unit.into()),
        };
        let seconds = field(
            SECONDS,
            "Part length",
            number(1.0, None, "s"),
            Some(OptionValue::Number(DEFAULT_SECONDS)),
        );
        let count = field(
            COUNT,
            "Number of parts",
            number(2.0, Some(PARTS_MAX as f64), "parts"),
            Some(OptionValue::Number(2.0)),
        );
        let options = vec![
            select(MODE, "Split at", &modes, POINTS),
            shown_when(seconds, MODE, EVERY),
            shown_when(count, MODE, PARTS),
            cut::field(),
        ];
        Self {
            descriptor: descriptor("video.split", "Split", "Split", options)
                .described("Cut a video into several parts."),
        }
    }
}

#[async_trait]
impl Operation for Split {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        is_one_video(files)
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::PerFile
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let [input] = inputs else {
            return Err(OpError::Unsupported);
        };
        let marked = Marked::read(ctx, input, options).await?;
        let parts = parts(options, &marked.marks, marked.duration)?;
        let cut = Cut::new(input.format.ok_or(OpError::Unsupported)?, options)?;
        let mut planned = Vec::with_capacity(parts.len());
        for (index, part) in parts.iter().enumerate() {
            let naming = Naming::Part {
                index: index as u32 + 1,
                format: cut.format(),
            };
            let output = ctx.planner().plan(&input.path, naming)?;
            let done = index as f32;
            let report = |fraction| ctx.progress((done + fraction) / parts.len() as f32, None);
            cut.write(ctx, &input.path, &marked.info, *part, output.path(), report)
                .await?;
            planned.push(output);
        }
        let files = planned
            .into_iter()
            .map(|output| ctx.planner().commit(output))
            .collect::<Result<_, _>>()?;
        Ok(JobOutput {
            files,
            ..JobOutput::default()
        })
    }
}

/// The time span of each part of a video `duration` seconds long.
fn parts(
    options: &OptionValues,
    marks: &MediaRanges,
    duration: f64,
) -> Result<Vec<TimeRange>, OpError> {
    let cuts: Vec<f64> = match options.text(MODE) {
        Some(EVERY) => {
            let length = options.number(SECONDS).unwrap_or(DEFAULT_SECONDS).max(1.0);
            let count = (duration / length - SLACK).ceil().max(1.0);
            if count > PARTS_MAX as f64 {
                return Err(OpError::InvalidOptions(format!(
                    "That makes more than {PARTS_MAX} parts. Choose a longer part length."
                )));
            }
            (1..count as usize).map(|n| n as f64 * length).collect()
        }
        Some(PARTS) => {
            let count = options.number(COUNT).unwrap_or(2.0);
            let count = count.clamp(2.0, PARTS_MAX as f64) as usize;
            (1..count)
                .map(|n| duration * n as f64 / count as f64)
                .collect()
        }
        _ => {
            let mut points: Vec<f64> = marks
                .points
                .iter()
                .copied()
                .filter(|point| *point > 0.0 && *point < duration)
                .collect();
            points.sort_by(f64::total_cmp);
            points.dedup();
            points
        }
    };
    if cuts.is_empty() {
        return Err(OpError::InvalidOptions(
            "That leaves the video in one piece. Add a point inside it, or choose a shorter part length.".into(),
        ));
    }
    let bounds: Vec<f64> = [&[0.0][..], &cuts, &[duration]].concat();
    Ok(bounds
        .windows(2)
        .map(|pair| TimeRange {
            start: pair[0],
            end: pair[1],
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(
        mode: &str,
        key: &str,
        value: f64,
        points: &[f64],
    ) -> Result<Vec<(f64, f64)>, OpError> {
        let mut options = OptionValues::default();
        options.insert(MODE, OptionValue::Text(mode.into()));
        options.insert(key, OptionValue::Number(value));
        let marks = MediaRanges {
            points: points.to_vec(),
            ..MediaRanges::default()
        };
        let parts = parts(&options, &marks, 10.0)?;
        Ok(parts.iter().map(|part| (part.start, part.end)).collect())
    }

    #[test]
    fn points_split_in_time_order_and_skip_the_ends() {
        let parts = split(POINTS, SECONDS, 0.0, &[7.5, 2.0, 0.0, 2.0, 10.0]).unwrap();
        assert_eq!(parts, [(0.0, 2.0), (2.0, 7.5), (7.5, 10.0)]);
        assert!(matches!(
            split(POINTS, SECONDS, 0.0, &[]),
            Err(OpError::InvalidOptions(_))
        ));
    }

    #[test]
    fn every_n_seconds_keeps_the_rest_in_the_last_part() {
        let parts = split(EVERY, SECONDS, 4.0, &[]).unwrap();
        assert_eq!(parts, [(0.0, 4.0), (4.0, 8.0), (8.0, 10.0)]);
        assert_eq!(split(EVERY, SECONDS, 5.0, &[]).unwrap().len(), 2);
        assert!(split(EVERY, SECONDS, 10.0, &[]).is_err());
        let mut options = OptionValues::default();
        options.insert(MODE, OptionValue::Text(EVERY.into()));
        options.insert(SECONDS, OptionValue::Number(1.0));
        assert!(super::parts(&options, &MediaRanges::default(), 5000.0).is_err());
    }

    #[test]
    fn equal_parts_share_the_duration() {
        let parts = split(PARTS, COUNT, 4.0, &[]).unwrap();
        assert_eq!(parts, [(0.0, 2.5), (2.5, 5.0), (5.0, 7.5), (7.5, 10.0)]);
    }
}
