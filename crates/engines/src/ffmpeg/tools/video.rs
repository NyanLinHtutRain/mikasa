//! Video tools that filter each video and keep its format: speed, crop, mute and rotate.
use super::cut::kept_format;
use super::speed::{self, VIDEO};
use super::{EDIT, are_videos, edited, is_one_video, plain};
use crate::ffmpeg::containers::Container;
use crate::ffmpeg::convert::{Encoding, Filters, filtered_args};
use crate::ffmpeg::os_args;
use crate::ffmpeg::presets::{Quality, Resolution};
use crate::ffmpeg::probe::{self, MediaInfo, StreamKind};
use crate::image::options::select;
use async_trait::async_trait;
use mikasa_core::detect::FileInfo;
use mikasa_core::edit::ImageEdit;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    EditorKind, Grouping, JobOutput, Operation, OperationDescriptor, OptionValues, Registry,
};
use mikasa_core::output::Naming;
use std::sync::Arc;

const TURN: &str = "turn";

pub(super) fn register(registry: &mut Registry) {
    for tool in Tool::ALL {
        registry.register(Arc::new(VideoTool::new(tool)));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Speed,
    Crop,
    Mute,
    Rotate,
}

impl Tool {
    const ALL: [Tool; 4] = [Tool::Speed, Tool::Crop, Tool::Mute, Tool::Rotate];
}

/// The filters a tool runs and how its output is named.
struct Edit {
    filters: Filters,
    /// How many times faster the output plays, for progress.
    speed: f64,
    suffix: &'static str,
}

struct VideoTool {
    tool: Tool,
    descriptor: OperationDescriptor,
}

impl VideoTool {
    fn new(tool: Tool) -> Self {
        let turns = [
            ("right", "90° right"),
            ("left", "90° left"),
            ("180", "180°"),
        ];
        let descriptor = match tool {
            Tool::Speed => plain(
                "video.speed",
                "Change speed",
                "FastForward",
                vec![speed::field_for(VIDEO)],
            )
            .described("Play a video faster or slower."),
            Tool::Crop => edited("video.crop", "Crop", "Crop", EditorKind::Crop, Vec::new())
                .described("Cut the picture down to the area you choose."),
            Tool::Mute => plain("video.mute", "Mute", "VolumeX", Vec::new())
                .described("Remove the sound from a video."),
            Tool::Rotate => plain(
                "video.rotate",
                "Rotate",
                "RotateCw",
                vec![select(TURN, "Rotate", &turns, "right")],
            )
            .described("Turn a video 90 or 180 degrees."),
        };
        Self { tool, descriptor }
    }
}

#[async_trait]
impl Operation for VideoTool {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        match self.tool {
            Tool::Crop => is_one_video(files),
            _ => are_videos(files),
        }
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
        let mut info = probe::probe(ctx.sidecars(), &input.path, ctx.cancel_token()).await?;
        let edit = edit(self.tool, &mut info, options)?;
        let format = kept_format(input.format.ok_or(OpError::Unsupported)?);
        let container = Container::of(format).ok_or(OpError::Unsupported)?;
        let naming = Naming::Suffixed {
            suffix: edit.suffix,
            format,
        };
        let output = ctx.planner().plan(&input.path, naming)?;
        let encoding = Encoding {
            quality: Quality::High,
            resolution: Resolution::Original,
            copy_video: true,
            copy_audio: true,
            bitrate: None,
        };
        let mut args = os_args(&["-i"]);
        args.push(input.path.as_path().into());
        let keep_metadata = ctx.settings().keep_metadata;
        args.extend(filtered_args(
            &info,
            container,
            encoding,
            &edit.filters,
            keep_metadata,
        )?);
        args.push(output.path().into());
        let duration = info.duration.map(|seconds| seconds / edit.speed);
        let report = |fraction| ctx.progress(fraction, None);
        crate::ffmpeg::run(ctx.sidecars(), &args, duration, ctx.cancel_token(), report).await?;
        Ok(JobOutput {
            files: vec![ctx.planner().commit(output)?],
            ..JobOutput::default()
        })
    }
}

/// What `tool` does to a video with `info`; Mute drops the audio streams from `info`.
fn edit(tool: Tool, info: &mut MediaInfo, options: &OptionValues) -> Result<Edit, OpError> {
    let video = info.video().ok_or(OpError::Unsupported)?;
    let only_video = |filter: String| Filters {
        video: Some(filter),
        audio: None,
    };
    Ok(match tool {
        Tool::Speed => {
            let speed = speed::read(options, VIDEO);
            // Without fps the encoder keeps the old frame timing and the length comes out wrong.
            let rate = video
                .frame_rate
                .as_ref()
                .map_or_else(String::new, |rate| format!(",fps={rate}"));
            Edit {
                filters: Filters {
                    video: Some(format!("setpts=PTS/{speed}{rate}")),
                    audio: Some(speed::tempo(speed)),
                },
                speed,
                suffix: "speed",
            }
        }
        Tool::Crop => {
            let (width, height) = video.display_size().ok_or(OpError::Unsupported)?;
            let area = ImageEdit::parse(options.get(EDIT), width, height)?
                .crop
                .ok_or_else(|| {
                    OpError::InvalidOptions(
                        "Draw the area to keep on the frame, then save again.".into(),
                    )
                })?;
            let filter = format!("crop={}:{}:{}:{}", area.width, area.height, area.x, area.y);
            Edit {
                filters: only_video(filter),
                speed: 1.0,
                suffix: "cropped",
            }
        }
        Tool::Mute => {
            info.streams
                .retain(|stream| stream.kind != StreamKind::Audio);
            Edit {
                filters: Filters::default(),
                speed: 1.0,
                suffix: "muted",
            }
        }
        Tool::Rotate => {
            let filter = match options.text(TURN) {
                Some("left") => "transpose=cclock",
                Some("180") => "hflip,vflip",
                _ => "transpose=clock",
            };
            Edit {
                filters: only_video(filter.into()),
                speed: 1.0,
                suffix: "rotated",
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::probe::Stream;
    use mikasa_core::operations::OptionValue;
    use serde_json::json;

    fn clip(rotation: i32) -> MediaInfo {
        let stream = |index, kind| Stream {
            index,
            kind,
            width: Some(320),
            height: Some(240),
            frame_rate: Some("30/1".into()),
            rotation,
            ..Stream::default()
        };
        MediaInfo {
            duration: Some(2.0),
            streams: vec![stream(0, StreamKind::Video), stream(1, StreamKind::Audio)],
        }
    }

    fn crop(area: serde_json::Value, rotation: i32) -> Result<Edit, OpError> {
        let mut options = OptionValues::default();
        options.insert(EDIT, OptionValue::Edit(json!({ "crop": area })));
        edit(Tool::Crop, &mut clip(rotation), &options)
    }

    #[test]
    fn crop_takes_the_area_in_shown_pixels() {
        let area = json!({ "x": 10, "y": 20, "width": 200, "height": 100 });
        let edit = crop(area.clone(), 0).unwrap();
        assert_eq!(edit.filters.video.as_deref(), Some("crop=200:100:10:20"));
        let tall = json!({ "x": 0, "y": 0, "width": 240, "height": 320 });
        assert!(crop(tall.clone(), 90).is_ok());
        assert!(matches!(crop(tall, 0), Err(OpError::InvalidOptions(_))));
        assert!(matches!(
            crop(serde_json::Value::Null, 0),
            Err(OpError::InvalidOptions(_))
        ));
    }

    #[test]
    fn mute_drops_the_audio_and_speed_filters_both_streams() {
        let mut info = clip(0);
        edit(Tool::Mute, &mut info, &OptionValues::default()).unwrap();
        assert!(info.audio().is_none() && info.video().is_some());
        let mut options = OptionValues::default();
        options.insert("speed", OptionValue::Number(0.25));
        let edit = edit(Tool::Speed, &mut clip(0), &options).unwrap();
        assert_eq!(
            edit.filters.video.as_deref(),
            Some("setpts=PTS/0.25,fps=30/1")
        );
        assert_eq!(edit.filters.audio.as_deref(), Some("atempo=0.5,atempo=0.5"));
    }
}
