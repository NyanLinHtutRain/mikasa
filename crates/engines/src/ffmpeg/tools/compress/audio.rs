use super::{Attempts, budget_kbps, quality, scaled_kbps, too_small};
use crate::compress::{self, Goal};
use crate::ffmpeg::audio::{average_args, max_kbps};
use crate::ffmpeg::containers::Container;
use crate::ffmpeg::os_args;
use crate::ffmpeg::presets::AudioCodec;
use crate::ffmpeg::probe::{self, MediaInfo};
use crate::ffmpeg::tools::plain;
use async_trait::async_trait;
use mikasa_core::catalog::{Family, Format};
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{Grouping, JobOutput, Operation, OperationDescriptor, OptionValues};
use mikasa_core::output::Naming;
use std::path::Path;
/// Encodes a target size may take, each correcting the last one's bitrate.
const TARGET_RUNS: usize = 4;
/// Re-encodes audio at a lower bitrate, by preset or to a target size.
pub(super) struct AudioCompress {
    descriptor: OperationDescriptor,
}
impl AudioCompress {
    pub(super) fn new() -> Self {
        Self {
            descriptor: plain("audio.compress", "Compress", "Shrink", compress::fields())
                .described("Make audio files smaller."),
        }
    }
}
/// Lossy formats keep their format; lossless ones become MP3.
fn output_format(from: Option<Format>) -> Format {
    let lossy = |format| Container::of(format).is_some_and(|c| !c.audio.is_lossless());
    from.filter(|format| lossy(*format)).unwrap_or(Format::Mp3)
}
#[async_trait]
impl Operation for AudioCompress {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }
    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty() && files.iter().all(|file| file.family == Some(Family::Audio))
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
        let format = output_format(input.format);
        let codec = Container::of(format).ok_or(OpError::Unsupported)?.audio;
        let info = probe::probe(ctx.sidecars(), &input.path, ctx.cancel_token()).await?;
        let job = Job {
            ctx,
            input,
            info,
            format,
        };
        let naming = Naming::Suffixed {
            suffix: "compressed",
            format,
        };
        let planned = ctx.planner().plan(&input.path, naming)?;
        let note = match compress::goal(options) {
            Goal::Preset(preset) => {
                let kbps = codec.preset_kbps(quality(preset));
                job.encode(kbps, planned.path(), 0.0, 1.0).await?;
                let size = tokio::fs::metadata(planned.path()).await?.len();
                (size >= input.size).then(|| compress::not_smaller(&input.name))
            }
            Goal::Target(target) => job.target(codec, target, planned.path()).await?,
        };
        Ok(JobOutput {
            files: vec![ctx.planner().commit(planned)?],
            text: note,
            ..JobOutput::default()
        })
    }
}
struct Job<'a> {
    ctx: &'a JobContext,
    input: &'a FileInfo,
    info: MediaInfo,
    format: Format,
}
impl Job<'_> {
    /// Encodes at the bitrate that fills the target, scaling it by how far each attempt missed.
    async fn target(
        &self,
        codec: AudioCodec,
        target: u64,
        output: &Path,
    ) -> Result<Option<String>, OpError> {
        let duration = self
            .info
            .duration
            .filter(|seconds| *seconds > 0.0)
            .ok_or(OpError::Unsupported)?;
        let (min, max) = (codec.min_kbps(), max_kbps(self.format).unwrap_or(320));
        let budget = budget_kbps(target, duration);
        if budget < f64::from(min) {
            return Err(too_small(&self.input.name, target, duration, min));
        }
        let mut attempts = Attempts::new(target)?;
        let mut kbps = budget.min(f64::from(max));
        let mut tried = Vec::new();
        for run in 0..TARGET_RUNS {
            let rounded = kbps.round() as u32;
            if tried.contains(&rounded) {
                break;
            }
            tried.push(rounded);
            let path = attempts.next_path();
            let (start, span) = (run as f32 / TARGET_RUNS as f32, 1.0 / TARGET_RUNS as f32);
            self.encode(rounded, &path, start, span).await?;
            let (size, close) = attempts.record(path).await?;
            if close {
                break;
            }
            kbps = scaled_kbps(rounded, size, target).clamp(f64::from(min), f64::from(max));
        }
        attempts.finish(&self.input.name, output).await
    }
    async fn encode(&self, kbps: u32, output: &Path, start: f32, span: f32) -> Result<(), OpError> {
        let mut args = os_args(&["-i"]);
        args.push(self.input.path.as_path().into());
        let keep_metadata = self.ctx.settings().keep_metadata;
        let from = self.input.format.ok_or(OpError::Unsupported)?;
        args.extend(average_args(
            &self.info,
            from,
            self.format,
            kbps,
            keep_metadata,
        )?);
        args.push(output.into());
        let report = |fraction: f32| self.ctx.progress(start + fraction * span, None);
        let (sidecars, cancel) = (self.ctx.sidecars(), self.ctx.cancel_token());
        crate::ffmpeg::run(sidecars, &args, self.info.duration, cancel, report).await
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lossy_formats_are_kept_and_lossless_ones_become_mp3() {
        assert_eq!(output_format(Some(Format::Ogg)), Format::Ogg);
        assert_eq!(output_format(Some(Format::M4a)), Format::M4a);
        assert_eq!(output_format(Some(Format::Wma)), Format::Wma);
        assert_eq!(output_format(Some(Format::Flac)), Format::Mp3);
        assert_eq!(output_format(Some(Format::Wav)), Format::Mp3);
        assert_eq!(output_format(Some(Format::Alac)), Format::Mp3);
    }
}
