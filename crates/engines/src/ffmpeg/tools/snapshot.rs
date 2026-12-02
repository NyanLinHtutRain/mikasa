use super::{Marked, descriptor, is_one_video};
use crate::ffmpeg::convert::map;
use crate::ffmpeg::os_args;
use crate::ffmpeg::presets::still_args;
use crate::ffmpeg::probe::Stream;
use crate::image::options::select;
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::edit::MediaRanges;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{Grouping, JobOutput, Operation, OperationDescriptor, OptionValues};
use mikasa_core::output::Naming;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::path::Path;
use tokio_util::sync::CancellationToken;

const FORMAT: &str = "imageFormat";

/// Saves the video frame at each marked point, or at the playhead when there are none.
pub(super) struct Snapshot {
    descriptor: OperationDescriptor,
}

impl Snapshot {
    pub(super) fn new() -> Self {
        let formats = [("png", "PNG"), ("jpg", "JPG")];
        let format = select(FORMAT, "Save as", &formats, "png");
        Self {
            descriptor: descriptor("video.snapshot", "Snapshot", "Camera", vec![format])
                .described("Save a frame from a video as an image."),
        }
    }
}

#[async_trait]
impl Operation for Snapshot {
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
        let video = marked.info.video().ok_or(OpError::Unsupported)?;
        let format = match options.text(FORMAT) {
            Some("jpg") => Format::Jpg,
            _ => Format::Png,
        };
        let times = times(&marked.marks);
        let mut planned = Vec::with_capacity(times.len());
        for (index, time) in times.iter().enumerate() {
            let naming = match times.len() {
                1 => Naming::Suffixed {
                    suffix: "snapshot",
                    format,
                },
                _ => Naming::Numbered {
                    suffix: "snapshot",
                    index: index as u32 + 1,
                    format,
                },
            };
            let output = ctx.planner().plan(&input.path, naming)?;
            let still = Still {
                input: &input.path,
                video,
                format,
                output: output.path(),
            };
            let at = time.to_string();
            // Past the last frame ffmpeg writes nothing; then keep the last frame of the final second.
            let (sidecars, cancel) = (ctx.sidecars(), ctx.cancel_token());
            let written = still
                .write(sidecars, cancel, &["-ss", &at], &["-frames:v", "1"])
                .await?
                || still
                    .write(sidecars, cancel, &["-sseof", "-1"], &[])
                    .await?;
            if !written {
                return Err(OpError::EngineFailed {
                    engine: Tool::Ffmpeg.name().into(),
                    details: format!("no video frame at {time} s"),
                });
            }
            planned.push(output);
            ctx.progress((index + 1) as f32 / times.len() as f32, None);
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

/// The marked points in time order, or the playhead when none are marked.
fn times(marks: &MediaRanges) -> Vec<f64> {
    if marks.points.is_empty() {
        return vec![marks.current];
    }
    let mut times = marks.points.clone();
    times.sort_by(f64::total_cmp);
    times.dedup();
    times
}

/// One frame of `video` saved to `output`.
pub(in crate::ffmpeg) struct Still<'a> {
    pub input: &'a Path,
    pub video: &'a Stream,
    pub format: Format,
    pub output: &'a Path,
}

impl Still<'_> {
    /// Seeks with `seek`, writes frames up to `limit` over each other, and tells whether one was written.
    pub async fn write(
        &self,
        sidecars: &Sidecars,
        cancel: &CancellationToken,
        seek: &[&str],
        limit: &[&str],
    ) -> Result<bool, OpError> {
        let mut args = os_args(seek);
        args.extend(os_args(&["-i"]));
        args.push(self.input.into());
        args.extend(map(self.video));
        args.extend(os_args(limit));
        args.extend(still_args(self.format));
        args.extend(os_args(&["-update", "1", "-f", "image2"]));
        args.push(self.output.into());
        crate::ffmpeg::run(sidecars, &args, None, cancel, |_| {}).await?;
        Ok(std::fs::metadata(self.output)?.len() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_come_in_time_order_and_the_playhead_stands_in_for_none() {
        let marks = MediaRanges {
            points: vec![4.0, 1.5, 4.0],
            current: 2.0,
            ..MediaRanges::default()
        };
        assert_eq!(times(&marks), [1.5, 4.0]);
        let playhead = MediaRanges {
            current: 2.0,
            ..MediaRanges::default()
        };
        assert_eq!(times(&playhead), [2.0]);
    }
}
