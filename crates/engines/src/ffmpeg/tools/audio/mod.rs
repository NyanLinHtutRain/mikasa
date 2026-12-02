//! Audio tools: trim, normalize, bleep, channels and speed.
mod bleep;
mod channels;
mod normalize;
mod speed;
mod trim;

use super::{Marked, descriptor, is_one, plain};
use crate::ffmpeg::os_args;
use crate::ffmpeg::probe::{self, MediaInfo};
use async_trait::async_trait;
use mikasa_core::catalog::Family;
use mikasa_core::detect::FileInfo;
use mikasa_core::edit::{MediaRanges, TimeRange};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OptionValues, Registry,
};
use mikasa_core::output::Naming;
use std::sync::Arc;

pub(super) fn register(registry: &mut Registry) {
    for tool in Tool::ALL {
        registry.register(Arc::new(AudioTool::new(tool)));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Trim,
    Normalize,
    Bleep,
    Channels,
    Speed,
}

impl Tool {
    const ALL: [Tool; 5] = [
        Tool::Trim,
        Tool::Normalize,
        Tool::Bleep,
        Tool::Channels,
        Tool::Speed,
    ];
}

/// What a tool does to the audio and how its output is named.
struct Edit {
    /// An ffmpeg audio filter graph, empty for none.
    filter: String,
    /// The part of the file kept; all of it when `None`.
    part: Option<TimeRange>,
    /// How many times faster the output plays, for progress.
    speed: f64,
    suffix: &'static str,
}

struct AudioTool {
    tool: Tool,
    descriptor: OperationDescriptor,
}

impl AudioTool {
    fn new(tool: Tool) -> Self {
        let descriptor = match tool {
            Tool::Trim => descriptor("audio.trim", "Trim", "Scissors", trim::fields())
                .described("Keep only the part of a recording you choose."),
            Tool::Normalize => plain(
                "audio.normalize",
                "Normalize",
                "AudioWaveform",
                normalize::fields(),
            )
            .described("Even out the loudness of a recording."),
            Tool::Bleep => descriptor("audio.bleep", "Bleep", "MicOff", bleep::fields())
                .described("Cover parts of a recording with a beep."),
            Tool::Channels => plain(
                "audio.channels",
                "Channels",
                "Headphones",
                channels::fields(),
            )
            .described("Switch between stereo and mono."),
            Tool::Speed => plain(
                "audio.speed",
                "Change speed",
                "FastForward",
                speed::fields(),
            )
            .described("Play audio faster or slower."),
        };
        Self { tool, descriptor }
    }

    /// Probes the input and, for editor tools, reads the marks.
    async fn read(
        &self,
        ctx: &JobContext,
        input: &FileInfo,
        options: &OptionValues,
    ) -> Result<(MediaInfo, MediaRanges), OpError> {
        if self.descriptor.editor.is_some() {
            let marked = Marked::read(ctx, input, options).await?;
            return Ok((marked.info, marked.marks));
        }
        let info = probe::probe(ctx.sidecars(), &input.path, ctx.cancel_token()).await?;
        Ok((info, MediaRanges::default()))
    }
}

#[async_trait]
impl Operation for AudioTool {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        if self.descriptor.editor.is_some() {
            return is_one(files, Family::Audio);
        }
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
        let (info, marks) = self.read(ctx, input, options).await?;
        let measuring = |fraction: f32| ctx.progress(fraction / 2.0, None);
        let edit = match self.tool {
            Tool::Trim => trim::edit(&marks, options)?,
            Tool::Normalize => normalize::edit(ctx, &input.path, &info, options, measuring).await?,
            Tool::Bleep => bleep::edit(&marks, options)?,
            Tool::Channels => channels::edit(&info, options)?,
            Tool::Speed => speed::edit(options),
        };
        let done = if self.tool == Tool::Normalize {
            0.5
        } else {
            0.0
        };
        let report = |fraction: f32| ctx.progress(done + fraction * (1.0 - done), None);
        write(ctx, input, &info, edit, report).await
    }
}

/// Re-encodes the first audio stream through the tool's filter, keeping the file's format.
async fn write(
    ctx: &JobContext,
    input: &FileInfo,
    info: &MediaInfo,
    edit: Edit,
    report: impl FnMut(f32) + Send,
) -> Result<JobOutput, OpError> {
    let format = input.format.ok_or(OpError::Unsupported)?;
    let naming = Naming::Suffixed {
        suffix: edit.suffix,
        format,
    };
    let output = ctx.planner().plan(&input.path, naming)?;
    let mut args = Vec::new();
    let mut duration = info.duration;
    if let Some(part) = edit.part {
        let length = part.end - part.start;
        args.extend(os_args(&[
            "-ss",
            &part.start.to_string(),
            "-t",
            &length.to_string(),
        ]));
        duration = Some(length);
    }
    args.extend(os_args(&["-i"]));
    args.push(input.path.as_path().into());
    let keep_metadata = ctx.settings().keep_metadata;
    let defaults = OptionValues::default();
    args.extend(crate::ffmpeg::audio::args(
        info,
        format,
        format,
        &defaults,
        keep_metadata,
    )?);
    if !edit.filter.is_empty() {
        args.extend(os_args(&["-af", &edit.filter]));
    }
    args.push(output.path().into());
    let duration = duration.map(|seconds| seconds / edit.speed);
    crate::ffmpeg::run(ctx.sidecars(), &args, duration, ctx.cancel_token(), report).await?;
    Ok(JobOutput {
        files: vec![ctx.planner().commit(output)?],
        ..JobOutput::default()
    })
}
