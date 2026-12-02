use super::{Attempts, budget_kbps, excess_kbps, quality, too_small};
use crate::compress::{self, Goal};
use crate::ffmpeg::containers::Container;
use crate::ffmpeg::convert::{Bitrate, Encoding, container_args};
use crate::ffmpeg::os_args;
use crate::ffmpeg::presets::{Quality, Resolution, VideoCodec};
use crate::ffmpeg::probe::{self, MediaInfo};
use crate::ffmpeg::tools::plain;
use crate::image::options::select;
use async_trait::async_trait;
use mikasa_core::catalog::{Family, Format};
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OptionField, OptionValues,
};
use mikasa_core::output::Naming;
use std::ffi::OsString;
use std::ops::Range;
use std::path::Path;
const CODEC: &str = "codec";
const H265: &str = "h265";
const MIN_VIDEO_KBPS: f64 = 100.0;
const MIN_AUDIO_KBPS: f64 = 32.0;
const MAX_AUDIO_KBPS: f64 = 128.0;
/// Second passes a target size may take; the last corrects the first's bitrate.
const SECOND_PASSES: usize = 2;
/// Re-encodes videos as H.264 or H.265 by quality preset or to a target size.
pub(super) struct VideoCompress {
    descriptor: OperationDescriptor,
}
impl VideoCompress {
    pub(super) fn new() -> Self {
        Self {
            descriptor: plain("video.compress", "Compress", "Shrink", fields())
                .described("Make videos smaller by quality or target size."),
        }
    }
}
fn fields() -> Vec<OptionField> {
    let codecs = [
        ("h264", "H.264 (plays everywhere)"),
        (H265, "H.265 (smaller, newer players)"),
    ];
    let mut fields = compress::fields();
    fields.push(select(CODEC, "Codec", &codecs, "h264"));
    fields.push(Resolution::field());
    fields
}
/// MP4, MOV and MKV keep their container; other videos become MP4.
fn output_format(from: Option<Format>) -> Format {
    match from {
        Some(format @ (Format::Mp4 | Format::Mov | Format::Mkv)) => format,
        _ => Format::Mp4,
    }
}
#[async_trait]
impl Operation for VideoCompress {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }
    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty() && files.iter().all(|file| file.family == Some(Family::Video))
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
        let mut container = Container::of(format).ok_or(OpError::Unsupported)?;
        if options.text(CODEC) == Some(H265) {
            container.video = Some(VideoCodec::H265);
        }
        let info = probe::probe(ctx.sidecars(), &input.path, ctx.cancel_token()).await?;
        let job = Job {
            ctx,
            input,
            info,
            container,
            encoding: Encoding {
                quality: Quality::Balanced,
                resolution: Resolution::from_options(options),
                copy_video: false,
                copy_audio: false,
                bitrate: None,
            },
        };
        let naming = Naming::Suffixed {
            suffix: "compressed",
            format,
        };
        let planned = ctx.planner().plan(&input.path, naming)?;
        let note = match compress::goal(options) {
            Goal::Preset(preset) => job.preset(quality(preset), planned.path()).await?,
            Goal::Target(target) => job.target(target, planned.path()).await?,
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
    container: Container,
    encoding: Encoding,
}
impl Job<'_> {
    async fn preset(mut self, quality: Quality, output: &Path) -> Result<Option<String>, OpError> {
        self.encoding.quality = quality;
        let args = self.args(&[])?;
        self.encode(args, output, 0.0..1.0).await?;
        let size = tokio::fs::metadata(output).await?.len();
        Ok((size >= self.input.size).then(|| compress::not_smaller(&self.input.name)))
    }
    /// Two-pass encoding at the bitrate that fills the target, with one corrected second pass when it misses.
    async fn target(mut self, target: u64, output: &Path) -> Result<Option<String>, OpError> {
        let duration = self
            .info
            .duration
            .filter(|seconds| *seconds > 0.0)
            .ok_or(OpError::Unsupported)?;
        let total = budget_kbps(target, duration);
        let (audio, min) = match self.info.audio() {
            Some(_) => (
                (total / 8.0).clamp(MIN_AUDIO_KBPS, MAX_AUDIO_KBPS),
                MIN_VIDEO_KBPS + MIN_AUDIO_KBPS,
            ),
            None => (0.0, MIN_VIDEO_KBPS),
        };
        let mut video = total - audio;
        if video < MIN_VIDEO_KBPS {
            return Err(too_small(&self.input.name, target, duration, min as u32));
        }
        let mut attempts = Attempts::new(target)?;
        let log: OsString = attempts.folder().join("pass").into();
        let runs = (SECOND_PASSES + 1) as f32;
        self.encoding.bitrate = Some(Bitrate {
            video: video as u32,
            audio: audio as u32,
        });
        let mut first =
            self.args(&[os_args(&["-pass", "1", "-passlogfile"]), vec![log.clone()]])?;
        first.extend(os_args(&["-an", "-f", "null", "-"]));
        self.run(first, 0.0..1.0 / runs).await?;
        for pass in 1..=SECOND_PASSES {
            let path = attempts.next_path();
            let args = self.args(&[os_args(&["-pass", "2", "-passlogfile"]), vec![log.clone()]])?;
            let progress = pass as f32 / runs..(pass + 1) as f32 / runs;
            self.encode(args, &path, progress).await?;
            let (size, close) = attempts.record(path).await?;
            video -= excess_kbps(size, target, duration);
            if close || video < MIN_VIDEO_KBPS {
                break;
            }
            self.encoding.bitrate = Some(Bitrate {
                video: video as u32,
                audio: audio as u32,
            });
        }
        attempts.finish(&self.input.name, output).await
    }
    /// The input and its encoded streams, followed by `extra`.
    fn args(&self, extra: &[Vec<OsString>]) -> Result<Vec<OsString>, OpError> {
        let mut args = os_args(&["-i"]);
        args.push(self.input.path.as_path().into());
        let keep_metadata = self.ctx.settings().keep_metadata;
        args.extend(container_args(
            &self.info,
            self.container,
            self.encoding,
            keep_metadata,
        )?);
        args.extend(extra.concat());
        Ok(args)
    }
    async fn encode(
        &self,
        mut args: Vec<OsString>,
        output: &Path,
        progress: Range<f32>,
    ) -> Result<(), OpError> {
        args.push(output.into());
        self.run(args, progress).await
    }
    async fn run(&self, args: Vec<OsString>, progress: Range<f32>) -> Result<(), OpError> {
        let span = progress.end - progress.start;
        let report = |fraction: f32| self.ctx.progress(progress.start + fraction * span, None);
        let duration = self.info.duration;
        crate::ffmpeg::run(
            self.ctx.sidecars(),
            &args,
            duration,
            self.ctx.cancel_token(),
            report,
        )
        .await
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mp4_mov_and_mkv_keep_their_container() {
        assert_eq!(output_format(Some(Format::Mov)), Format::Mov);
        assert_eq!(output_format(Some(Format::Mkv)), Format::Mkv);
        assert_eq!(output_format(Some(Format::Webm)), Format::Mp4);
        assert_eq!(output_format(Some(Format::Avi)), Format::Mp4);
        assert_eq!(output_format(None), Format::Mp4);
    }
}
