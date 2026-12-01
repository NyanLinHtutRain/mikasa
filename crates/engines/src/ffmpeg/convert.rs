use super::audio;
use super::containers::{Action, Container};
use super::gif::{self, Gif};
use super::os_args;
use super::presets::{Quality, Resolution};
use super::probe::{self, MediaInfo, Stream};
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Family, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionField, OptionValues};
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

const VIDEO_OUTPUTS: [Format; 6] = [
    Format::Mp4,
    Format::Mov,
    Format::Mkv,
    Format::Webm,
    Format::Avi,
    Format::Wmv,
];
const AUDIO_OUTPUTS: [Format; 2] = [Format::Mp3, Format::M4a];

/// Adds the CONV-VID rows (video and GIF input to every video output, GIF, MP3 and M4A) and CONV-AUD rows.
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let engine: Arc<dyn ConvertEngine> = Arc::new(MediaEngine);
    let video: Vec<Format> = Format::ALL
        .iter()
        .copied()
        .filter(|format| format.family() == Family::Video)
        .collect();
    let audio: Vec<Format> = Format::ALL
        .iter()
        .copied()
        .filter(|format| format.family() == Family::Audio)
        .collect();
    let mut add = |inputs: &[Format], output: Format, options: Vec<OptionField>| {
        table.add(ConversionRow {
            inputs: inputs
                .iter()
                .copied()
                .filter(|input| *input != output)
                .collect(),
            output,
            steps: vec![Step {
                engine: engine.clone(),
                to: output,
            }],
            options,
            combine: None,
        });
    };
    let video_and_gif = [video.as_slice(), &[Format::Gif]].concat();
    for output in VIDEO_OUTPUTS {
        add(
            &video_and_gif,
            output,
            vec![Quality::field(), Resolution::field()],
        );
    }
    add(&video, Format::Gif, gif::fields());
    for output in AUDIO_OUTPUTS {
        add(&video, output, vec![Quality::field()]);
    }
    for output in audio::OUTPUTS {
        add(&audio, output, audio::fields(output));
    }
}

struct MediaEngine;

#[async_trait]
impl ConvertEngine for MediaEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        from: Format,
        to: Format,
        options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let info = probe::probe(ctx.sidecars(), input, ctx.cancel_token()).await?;
        let keep_metadata = ctx.settings().keep_metadata;
        let (seek, streams, duration) = if to == Format::Gif {
            let gif = Gif::from_options(options)?;
            let video = info.video().ok_or(OpError::Unsupported)?;
            let mut streams = map(video);
            streams.extend(gif.output_args());
            (gif.input_args(), streams, gif.duration(info.duration))
        } else if from.family() == Family::Audio {
            let streams = audio::args(&info, from, to, options, keep_metadata)?;
            (Vec::new(), streams, info.duration)
        } else {
            let container = Container::of(to).ok_or(OpError::Unsupported)?;
            let encoding = Encoding::from_options(options);
            let streams = container_args(&info, container, encoding, keep_metadata)?;
            (Vec::new(), streams, info.duration)
        };
        let mut args = seek;
        args.extend(os_args(&["-i"]));
        args.push(input.into());
        args.extend(streams);
        args.push(output.into());
        let report = |fraction| ctx.progress(fraction, None);
        super::run(ctx.sidecars(), &args, duration, ctx.cancel_token(), report).await
    }
}

/// How streams that are not copied are encoded, and whether each stream may be copied at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Encoding {
    pub quality: Quality,
    pub resolution: Resolution,
    pub copy_video: bool,
    pub copy_audio: bool,
    /// Average bitrates that replace the quality's encoder levels, for target sizes.
    pub bitrate: Option<Bitrate>,
}
/// Average bitrates in kbps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bitrate {
    pub video: u32,
    pub audio: u32,
}
impl Encoding {
    /// The conversion options; the video is copied only at the original resolution.
    fn from_options(options: &OptionValues) -> Self {
        let resolution = Resolution::from_options(options);
        Self {
            quality: Quality::from_options(options),
            resolution,
            copy_video: resolution == Resolution::Original,
            copy_audio: true,
            bitrate: None,
        }
    }
}

/// Filters a tool runs on the streams; a filtered stream is always re-encoded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Filters {
    pub video: Option<String>,
    pub audio: Option<String>,
}

/// Maps the main video and first audio stream, copying each one `container` can take as it is.
pub(super) fn container_args(
    info: &MediaInfo,
    container: Container,
    encoding: Encoding,
    keep_metadata: bool,
) -> Result<Vec<OsString>, OpError> {
    filtered_args(
        info,
        container,
        encoding,
        &Filters::default(),
        keep_metadata,
    )
}

/// Like `container_args`, running `filters` before the streams are encoded.
pub(super) fn filtered_args(
    info: &MediaInfo,
    container: Container,
    encoding: Encoding,
    filters: &Filters,
    keep_metadata: bool,
) -> Result<Vec<OsString>, OpError> {
    let Encoding {
        quality,
        resolution,
        copy_video,
        copy_audio,
        bitrate,
    } = encoding;
    let video = info.video().zip(container.video);
    if video.is_none() && info.audio().is_none() {
        return Err(OpError::Unsupported);
    }
    let mut args = Vec::new();
    if let Some((stream, codec)) = video {
        args.extend(map(stream));
        let copy = copy_video
            && filters.video.is_none()
            && container.video_action(&stream.codec) == Some(Action::Copy);
        if copy {
            args.extend(os_args(&["-c:v", "copy"]));
        } else {
            let scale = resolution.filter();
            let graph = match &filters.video {
                Some(filter) => format!("{filter},{scale}"),
                None => scale,
            };
            args.extend(os_args(&["-vf", &graph]));
            args.extend(match bitrate {
                Some(bitrate) => codec.bitrate_args(bitrate.video),
                None => codec.args(quality),
            });
        }
    }
    if let Some(stream) = info.audio() {
        args.extend(map(stream));
        let kbps = bitrate.map_or_else(|| container.audio.preset_kbps(quality), |b| b.audio);
        match &filters.audio {
            Some(filter) => {
                args.extend(os_args(&["-af", filter]));
                args.extend(container.audio.args(kbps));
            }
            None => args.extend(match container.audio_action(&stream.codec) {
                Action::Copy if copy_audio => os_args(&["-c:a", "copy"]),
                _ => container.audio.args(kbps),
            }),
        }
    }
    if !keep_metadata {
        args.extend(os_args(&["-map_metadata", "-1"]));
    }
    args.extend(os_args(&["-f", container.muxer]));
    Ok(args)
}

pub(super) fn map(stream: &Stream) -> Vec<OsString> {
    os_args(&["-map", &format!("0:{}", stream.index)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::probe::StreamKind;
    use mikasa_core::operations::OptionValue;

    fn stream(index: usize, kind: StreamKind, codec: &str) -> Stream {
        Stream {
            index,
            kind,
            codec: codec.into(),
            width: Some(320),
            height: Some(240),
            bits: None,
            sample_rate: None,
            channels: None,
            ..Stream::default()
        }
    }

    fn media(streams: Vec<Stream>) -> MediaInfo {
        MediaInfo {
            duration: Some(1.0),
            streams,
        }
    }

    fn h264_with(audio: &str) -> MediaInfo {
        media(vec![
            stream(0, StreamKind::Audio, audio),
            stream(1, StreamKind::Video, "h264"),
        ])
    }

    fn args(info: &MediaInfo, to: Format, options: &OptionValues, keep: bool) -> String {
        let encoding = Encoding::from_options(options);
        let args = container_args(info, Container::of(to).unwrap(), encoding, keep).unwrap();
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        args.join(" ")
    }

    #[test]
    fn supported_streams_are_copied_and_others_encoded() {
        let options = OptionValues::default();
        assert_eq!(
            args(&h264_with("aac"), Format::Mp4, &options, true),
            "-map 0:1 -c:v copy -map 0:0 -c:a copy -f mp4"
        );
        let webm = args(&h264_with("aac"), Format::Webm, &options, true);
        assert!(webm.contains("-c:v libvpx-vp9 -crf 32"), "{webm}");
        assert!(webm.contains("-c:a libopus -b:a 96k"), "{webm}");
    }

    #[test]
    fn a_chosen_resolution_re_encodes_the_video() {
        let mut options = OptionValues::default();
        options.insert("resolution", OptionValue::Text("480".into()));
        options.insert("preset", OptionValue::Text("small".into()));
        let mkv = args(&h264_with("aac"), Format::Mkv, &options, true);
        assert!(mkv.contains(&Resolution::P480.filter()), "{mkv}");
        assert!(mkv.contains("-crf 28"), "{mkv}");
        assert!(mkv.contains("-c:a copy"), "{mkv}");
    }

    #[test]
    fn audio_outputs_take_only_the_audio() {
        let mp3 = args(
            &h264_with("aac"),
            Format::Mp3,
            &OptionValues::default(),
            true,
        );
        assert_eq!(mp3, "-map 0:0 -c:a libmp3lame -b:a 128k -f mp3");
        let silent = media(vec![stream(0, StreamKind::Video, "h264")]);
        let container = Container::of(Format::M4a).unwrap();
        let encoding = Encoding::from_options(&OptionValues::default());
        let result = container_args(&silent, container, encoding, true);
        assert!(matches!(result, Err(OpError::Unsupported)));
    }

    #[test]
    fn filtered_streams_are_re_encoded_through_the_filter() {
        let filters = Filters {
            video: Some("hflip".into()),
            audio: Some("atempo=2".into()),
        };
        let container = Container::of(Format::Mp4).unwrap();
        let encoding = Encoding::from_options(&OptionValues::default());
        let args = filtered_args(&h264_with("aac"), container, encoding, &filters, true).unwrap();
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        let args = args.join(" ");
        assert!(args.contains("-vf hflip,scale="), "{args}");
        assert!(args.contains("-af atempo=2 -c:a aac"), "{args}");
        assert!(!args.contains("copy"), "{args}");
    }

    #[test]
    fn metadata_is_dropped_only_when_the_setting_is_off() {
        let options = OptionValues::default();
        assert!(!args(&h264_with("aac"), Format::Mov, &options, true).contains("-map_metadata"));
        assert!(args(&h264_with("aac"), Format::Mov, &options, false).contains("-map_metadata -1"));
    }

    #[test]
    fn cover_art_is_not_mapped_as_video() {
        let info = media(vec![
            stream(0, StreamKind::Audio, "mp3"),
            stream(1, StreamKind::Cover, "mjpeg"),
        ]);
        let mp4 = args(&info, Format::Mp4, &OptionValues::default(), true);
        assert_eq!(mp4, "-map 0:0 -c:a copy -f mp4");
    }
}
