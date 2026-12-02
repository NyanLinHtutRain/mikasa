//! Join (VID-3): videos with matching streams are copied one after another, others re-encoded.
use super::are_videos;
use super::cut::kept_format;
use super::plain;
use crate::ffmpeg::containers::{Action, Container};
use crate::ffmpeg::os_args;
use crate::ffmpeg::presets::Quality;
use crate::ffmpeg::probe::{self, MediaInfo, Stream};
use crate::image::options::field;
use async_trait::async_trait;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OptionKind, OptionValues,
};
use mikasa_core::output::Naming;
use std::ffi::OsString;
use std::path::{self, Path};

const ORDER: &str = "order";

/// Joins several videos into one, in the order the user chose.
pub(super) struct Join {
    descriptor: OperationDescriptor,
}

impl Join {
    pub(super) fn new() -> Self {
        let order = field(ORDER, "Order", OptionKind::Order, None);
        Self {
            descriptor: plain("video.join", "Join", "Combine", vec![order])
                .described("Join several videos into one."),
        }
    }
}

/// One input, probed.
struct Part<'a> {
    input: &'a FileInfo,
    info: MediaInfo,
    duration: f64,
}

#[async_trait]
impl Operation for Join {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        files.len() > 1 && are_videos(files)
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::Combined
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let mut parts = Vec::with_capacity(inputs.len());
        for index in options.order(ORDER, inputs.len())? {
            let input = &inputs[index];
            let info = probe::probe(ctx.sidecars(), &input.path, ctx.cancel_token()).await?;
            let duration = info
                .duration
                .filter(|seconds| *seconds > 0.0)
                .ok_or(OpError::Unsupported)?;
            if info.video().is_none() {
                return Err(OpError::Unsupported);
            }
            parts.push(Part {
                input,
                info,
                duration,
            });
        }
        let first = &parts[0];
        let format = kept_format(first.input.format.ok_or(OpError::Unsupported)?);
        let container = Container::of(format).ok_or(OpError::Unsupported)?;
        let naming = Naming::Combined {
            suffix: "joined",
            format,
        };
        let output = ctx.planner().plan(&first.input.path, naming)?;
        let folder = tempfile::tempdir()?;
        let list = folder.path().join("list.txt");
        let copy = copies(&parts, container) && write_list(&parts, &list)?;
        let mut args = if copy {
            copy_args(&first.info, &list)
        } else {
            encode_args(&parts, container)?
        };
        if !ctx.settings().keep_metadata {
            args.extend(os_args(&["-map_metadata", "-1"]));
        }
        args.extend(os_args(&["-f", container.muxer]));
        args.push(output.path().into());
        let total = parts.iter().map(|part| part.duration).sum();
        let report = |fraction| ctx.progress(fraction, None);
        crate::ffmpeg::run(
            ctx.sidecars(),
            &args,
            Some(total),
            ctx.cancel_token(),
            report,
        )
        .await?;
        Ok(JobOutput {
            files: vec![ctx.planner().commit(output)?],
            ..JobOutput::default()
        })
    }
}

/// Whether the parts share a format and stream setup that `container` takes as it is.
fn copies(parts: &[Part], container: Container) -> bool {
    let first = &parts[0];
    let fits = first
        .info
        .video()
        .is_some_and(|video| container.video_action(&video.codec) == Some(Action::Copy))
        && first
            .info
            .audio()
            .is_none_or(|audio| container.audio_action(&audio.codec) == Action::Copy);
    fits && parts.iter().all(|part| {
        part.input.format == first.input.format
            && setup(part.info.video()) == setup(first.info.video())
            && setup(part.info.audio()) == setup(first.info.audio())
    })
}

type Setup<'a> = (
    usize,
    &'a str,
    Option<(u32, u32)>,
    i32,
    Option<&'a str>,
    Option<&'a str>,
    Option<u32>,
    Option<u32>,
);

/// What must be equal for a stream to continue another without re-encoding.
fn setup(stream: Option<&Stream>) -> Option<Setup<'_>> {
    stream.map(|stream| {
        (
            stream.index,
            stream.codec.as_str(),
            stream.width.zip(stream.height),
            stream.rotation,
            stream.pixel_format.as_deref(),
            stream.extradata.as_deref(),
            stream.sample_rate,
            stream.channels,
        )
    })
}

/// Writes the concat demuxer's list; false when a path cannot be written in it.
fn write_list(parts: &[Part], list: &Path) -> Result<bool, OpError> {
    let mut text = String::new();
    for part in parts {
        let path = path::absolute(&part.input.path)?;
        let Some(path) = path.to_str().filter(|path| !path.contains(['\n', '\r'])) else {
            return Ok(false);
        };
        text.push_str(&format!("file '{}'\n", path.replace('\'', r"'\''")));
    }
    std::fs::write(list, text)?;
    Ok(true)
}

fn copy_args(first: &MediaInfo, list: &Path) -> Vec<OsString> {
    let mut args = os_args(&["-f", "concat", "-safe", "0", "-i"]);
    args.push(list.into());
    for stream in [first.video(), first.audio()].into_iter().flatten() {
        args.extend(os_args(&["-map", &format!("0:{}", stream.index)]));
    }
    args.extend(os_args(&["-c", "copy"]));
    args
}

/// Decodes every part, fits its picture into the first one's and encodes the joined streams.
fn encode_args(parts: &[Part], container: Container) -> Result<Vec<OsString>, OpError> {
    let codec = container.video.ok_or(OpError::Unsupported)?;
    let (width, height) = parts[0]
        .info
        .video()
        .and_then(Stream::display_size)
        .ok_or(OpError::Unsupported)?;
    let even = |side: u32| (side / 2 * 2).max(2);
    let graph = join_graph(parts, even(width), even(height));
    let mut args = Vec::new();
    for part in parts {
        args.extend(os_args(&["-i"]));
        args.push(part.input.path.as_path().into());
    }
    args.extend(os_args(&["-filter_complex", &graph, "-map", "[v]"]));
    args.extend(codec.args(Quality::High));
    if parts.iter().any(|part| part.info.audio().is_some()) {
        args.extend(os_args(&["-map", "[a]"]));
        let kbps = container.audio.preset_kbps(Quality::High);
        args.extend(container.audio.args(kbps));
    }
    Ok(args)
}

/// A filter graph that joins the parts into `[v]` and, when any has sound, `[a]`; silent parts get silence.
fn join_graph(parts: &[Part], width: u32, height: u32) -> String {
    let audio = parts.iter().any(|part| part.info.audio().is_some());
    let mut graph = String::new();
    let mut joined = String::new();
    for (index, part) in parts.iter().enumerate() {
        if let Some(video) = part.info.video() {
            graph.push_str(&format!(
                "[{index}:{}]scale={width}:{height}:force_original_aspect_ratio=decrease,\
                 pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1[v{index}];",
                video.index
            ));
        }
        joined.push_str(&format!("[v{index}]"));
        if !audio {
            continue;
        }
        match part.info.audio() {
            Some(sound) => graph.push_str(&format!("[{index}:{}]anull[a{index}];", sound.index)),
            None => graph.push_str(&format!(
                "anullsrc=r=48000:cl=stereo,atrim=end={}[a{index}];",
                part.duration
            )),
        }
        joined.push_str(&format!("[a{index}]"));
    }
    let outputs = if audio { "[v][a]" } else { "[v]" };
    format!(
        "{graph}{joined}concat=n={}:v=1:a={}{outputs}",
        parts.len(),
        u8::from(audio)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::probe::StreamKind;
    use mikasa_core::catalog::{Family, Format};
    use std::path::PathBuf;

    fn file(name: &str, format: Format) -> FileInfo {
        FileInfo {
            path: PathBuf::from(name),
            name: name.into(),
            size: 1,
            format: Some(format),
            family: Some(Family::Video),
            is_dir: false,
            reason: None,
        }
    }

    fn info(width: u32, audio: Option<&str>) -> MediaInfo {
        let mut streams = vec![Stream {
            index: 0,
            kind: StreamKind::Video,
            codec: "h264".into(),
            width: Some(width),
            height: Some(240),
            extradata: Some("CRC32:1".into()),
            ..Stream::default()
        }];
        if let Some(codec) = audio {
            streams.push(Stream {
                index: 1,
                kind: StreamKind::Audio,
                codec: codec.into(),
                sample_rate: Some(44_100),
                channels: Some(2),
                ..Stream::default()
            });
        }
        MediaInfo {
            duration: Some(2.0),
            streams,
        }
    }

    fn part<'a>(input: &'a FileInfo, info: MediaInfo) -> Part<'a> {
        Part {
            input,
            info,
            duration: 2.0,
        }
    }

    #[test]
    fn only_matching_streams_are_copied() {
        let mp4 = Container::of(Format::Mp4).unwrap();
        let (a, b) = (file("a.mp4", Format::Mp4), file("b.mp4", Format::Mp4));
        let same = [
            part(&a, info(320, Some("aac"))),
            part(&b, info(320, Some("aac"))),
        ];
        assert!(copies(&same, mp4));
        let wider = [
            part(&a, info(320, Some("aac"))),
            part(&b, info(640, Some("aac"))),
        ];
        assert!(!copies(&wider, mp4));
        let silent = [part(&a, info(320, Some("aac"))), part(&b, info(320, None))];
        assert!(!copies(&silent, mp4));
        let mkv = file("c.mkv", Format::Mkv);
        let other = [
            part(&a, info(320, Some("aac"))),
            part(&mkv, info(320, Some("aac"))),
        ];
        assert!(!copies(&other, mp4));
        let opus = [
            part(&a, info(320, Some("opus"))),
            part(&b, info(320, Some("opus"))),
        ];
        assert!(!copies(&opus, mp4));
    }

    #[test]
    fn silent_parts_get_silence_in_the_joined_graph() {
        let (a, b) = (file("a.mp4", Format::Mp4), file("b.mp4", Format::Mp4));
        let parts = [part(&a, info(320, None)), part(&b, info(640, Some("aac")))];
        let graph = join_graph(&parts, 320, 240);
        assert!(graph.contains("[0:0]scale=320:240:force_original_aspect_ratio=decrease"));
        assert!(graph.contains("anullsrc=r=48000:cl=stereo,atrim=end=2[a0];"));
        assert!(graph.contains("[1:1]anull[a1];"));
        assert!(
            graph.ends_with("[v0][a0][v1][a1]concat=n=2:v=1:a=1[v][a]"),
            "{graph}"
        );
        let quiet = [part(&a, info(320, None)), part(&b, info(320, None))];
        assert!(join_graph(&quiet, 320, 240).ends_with("[v0][v1]concat=n=2:v=1:a=0[v]"));
    }

    #[test]
    fn list_paths_quote_single_quotes() {
        let folder = tempfile::tempdir().unwrap();
        let input = file("it's.mp4", Format::Mp4);
        let list = folder.path().join("list.txt");
        assert!(write_list(&[part(&input, info(320, None))], &list).unwrap());
        let text = std::fs::read_to_string(list).unwrap();
        let path = path::absolute("it's.mp4").unwrap();
        let quoted = path.to_str().unwrap().replace('\'', r"'\''");
        assert_eq!(text, format!("file '{quoted}'\n"));
        assert!(text.contains(r"it'\''s.mp4"));
    }
}
