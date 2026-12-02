use super::cut::{self, Cut};
use super::{Marked, descriptor, is_one_video};
use async_trait::async_trait;
use mikasa_core::detect::FileInfo;
use mikasa_core::edit::TimeRange;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{Grouping, JobOutput, Operation, OperationDescriptor, OptionValues};
use mikasa_core::output::Naming;

/// Keeps the one range marked in the media editor.
pub(super) struct Trim {
    descriptor: OperationDescriptor,
}

impl Trim {
    pub(super) fn new() -> Self {
        Self {
            descriptor: descriptor("video.trim", "Trim", "Scissors", vec![cut::field()])
                .described("Keep only the part of a video you choose."),
        }
    }
}

#[async_trait]
impl Operation for Trim {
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
        let range = kept(&marked.marks.ranges)?;
        let cut = Cut::new(input.format.ok_or(OpError::Unsupported)?, options)?;
        let naming = Naming::Suffixed {
            suffix: "trimmed",
            format: cut.format(),
        };
        let output = ctx.planner().plan(&input.path, naming)?;
        let report = |fraction| ctx.progress(fraction, None);
        cut.write(ctx, &input.path, &marked.info, range, output.path(), report)
            .await?;
        Ok(JobOutput {
            files: vec![ctx.planner().commit(output)?],
            ..JobOutput::default()
        })
    }
}

pub(super) fn kept(ranges: &[TimeRange]) -> Result<TimeRange, OpError> {
    match ranges {
        [range] => Ok(*range),
        [] => Err(OpError::InvalidOptions(
            "Mark the part to keep: press I where it starts and O where it ends.".into(),
        )),
        _ => Err(OpError::InvalidOptions(
            "Mark only one part to keep. Remove the other ranges and save again.".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_exactly_one_range() {
        let range = TimeRange {
            start: 1.0,
            end: 2.0,
        };
        assert_eq!(kept(&[range]).unwrap(), range);
        assert!(matches!(kept(&[]), Err(OpError::InvalidOptions(_))));
        assert!(matches!(
            kept(&[range, range]),
            Err(OpError::InvalidOptions(_))
        ));
    }
}
