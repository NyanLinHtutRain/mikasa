use mikasa_core::errors::OpError;
use mikasa_core::sidecar::{Sidecars, Tool};
use serde::Deserialize;
use std::ffi::OsString;
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// What ffprobe found in a media file.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    /// Seconds, when the container knows it.
    pub duration: Option<f64>,
    pub streams: Vec<Stream>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stream {
    /// ffmpeg's stream index, as used in `-map 0:<index>`.
    pub index: usize,
    pub kind: StreamKind,
    /// ffprobe's `codec_name`, for example `h264` or `aac`.
    pub codec: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Bits per sample of lossless audio, for example 24.
    pub bits: Option<u32>,
    /// Audio samples per second, for example 44100.
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    /// Degrees the display matrix turns the picture.
    pub rotation: i32,
    pub pixel_format: Option<String>,
    /// Average frames per second as ffprobe writes it, such as `30000/1001`.
    pub frame_rate: Option<String>,
    /// A hash of the codec's setup data, such as H.264 parameter sets.
    pub extradata: Option<String>,
}

impl Stream {
    /// Width and height as shown, after the display rotation.
    pub fn display_size(&self) -> Option<(u32, u32)> {
        let size = self.width.zip(self.height)?;
        Some(match self.rotation.rem_euclid(180) {
            90 => (size.1, size.0),
            _ => size,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    /// A still picture attached as cover art.
    Cover,
    #[default]
    Other,
}

impl MediaInfo {
    pub fn video(&self) -> Option<&Stream> {
        self.first(StreamKind::Video)
    }

    pub fn audio(&self) -> Option<&Stream> {
        self.first(StreamKind::Audio)
    }
    pub fn cover(&self) -> Option<&Stream> {
        self.first(StreamKind::Cover)
    }

    fn first(&self, kind: StreamKind) -> Option<&Stream> {
        self.streams.iter().find(|stream| stream.kind == kind)
    }
}

/// Reads the streams, codecs and duration of `input`.
pub async fn probe(
    sidecars: &Sidecars,
    input: &Path,
    cancel: &CancellationToken,
) -> Result<MediaInfo, OpError> {
    let json = ffprobe(sidecars, input, &[], cancel).await?;
    parse(&json).map_err(failed)
}

pub(super) async fn ffprobe(
    sidecars: &Sidecars,
    input: &Path,
    extra: &[&str],
    cancel: &CancellationToken,
) -> Result<String, OpError> {
    let mut args: Vec<OsString> = [
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        "-show_data_hash",
        "CRC32",
    ]
    .iter()
    .chain(extra)
    .map(OsString::from)
    .collect();
    args.push(input.into());
    let mut json = String::new();
    let mut collect = |line: &str| {
        json.push_str(line);
        json.push('\n');
    };
    sidecars
        .run(Tool::Ffprobe, &args, cancel, Some(&mut collect))
        .await?;
    Ok(json)
}

pub(super) fn failed(error: serde_json::Error) -> OpError {
    OpError::EngineFailed {
        engine: Tool::Ffprobe.name().into(),
        details: error.to_string(),
    }
}

pub(super) fn parse(json: &str) -> serde_json::Result<MediaInfo> {
    let output: Output = serde_json::from_str(json)?;
    Ok(MediaInfo {
        duration: output.format.duration.and_then(|text| text.parse().ok()),
        streams: output.streams.into_iter().map(Stream::from).collect(),
    })
}

#[derive(Deserialize)]
struct Output {
    #[serde(default)]
    streams: Vec<RawStream>,
    #[serde(default)]
    format: RawFormat,
}

#[derive(Deserialize, Default)]
struct RawFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct RawStream {
    #[serde(default)]
    index: usize,
    codec_type: Option<String>,
    #[serde(default)]
    codec_name: String,
    width: Option<u32>,
    height: Option<u32>,
    bits_per_raw_sample: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    pix_fmt: Option<String>,
    avg_frame_rate: Option<String>,
    extradata_hash: Option<String>,
    #[serde(default)]
    side_data_list: Vec<SideData>,
    #[serde(default)]
    disposition: Disposition,
}

#[derive(Deserialize)]
struct SideData {
    rotation: Option<f64>,
}

#[derive(Deserialize, Default)]
struct Disposition {
    #[serde(default)]
    attached_pic: u8,
}

impl From<RawStream> for Stream {
    fn from(raw: RawStream) -> Self {
        let kind = match raw.codec_type.as_deref() {
            Some("video") if raw.disposition.attached_pic == 1 => StreamKind::Cover,
            Some("video") => StreamKind::Video,
            Some("audio") => StreamKind::Audio,
            Some("subtitle") => StreamKind::Subtitle,
            _ => StreamKind::Other,
        };
        Self {
            index: raw.index,
            kind,
            codec: raw.codec_name,
            width: raw.width,
            height: raw.height,
            bits: raw.bits_per_raw_sample.and_then(|text| text.parse().ok()),
            sample_rate: raw.sample_rate.and_then(|text| text.parse().ok()),
            channels: raw.channels,
            rotation: raw
                .side_data_list
                .iter()
                .find_map(|data| data.rotation)
                .map_or(0, |degrees| degrees.round() as i32),
            pixel_format: raw.pix_fmt,
            frame_rate: raw.avg_frame_rate.filter(|rate| !rate.starts_with('0')),
            extradata: raw.extradata_hash,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_art_is_not_the_video_stream() {
        let json = r#"{
            "streams": [
                {"index": 0, "codec_type": "audio", "codec_name": "flac", "bits_per_raw_sample": "24",
                 "sample_rate": "44100", "channels": 2},
                {"index": 1, "codec_type": "video", "codec_name": "mjpeg", "width": 500, "height": 500,
                 "disposition": {"attached_pic": 1}}
            ],
            "format": {"duration": "3.500000"}
        }"#;
        let info = parse(json).unwrap();
        assert_eq!(info.duration, Some(3.5));
        assert_eq!(
            info.audio().map(|stream| stream.codec.as_str()),
            Some("flac")
        );
        assert_eq!(info.streams[0].bits, Some(24));
        assert_eq!(info.streams[0].sample_rate, Some(44100));
        assert_eq!(info.streams[0].channels, Some(2));
        assert_eq!(info.video(), None);
        assert_eq!(info.cover().map(|stream| stream.index), Some(1));
    }

    #[test]
    fn a_quarter_turn_swaps_the_shown_size() {
        let json = r#"{
            "streams": [
                {"codec_type": "video", "codec_name": "h264", "width": 320, "height": 240,
                 "pix_fmt": "yuv420p", "avg_frame_rate": "25/1", "extradata_hash": "CRC32:4848b3ed",
                 "side_data_list": [{"side_data_type": "Display Matrix", "rotation": -90}]}
            ],
            "format": {}
        }"#;
        let video = parse(json).unwrap().video().unwrap().clone();
        assert_eq!(video.rotation, -90);
        assert_eq!(video.display_size(), Some((240, 320)));
        assert_eq!(video.pixel_format.as_deref(), Some("yuv420p"));
        assert_eq!(video.frame_rate.as_deref(), Some("25/1"));
        assert_eq!(video.extradata.as_deref(), Some("CRC32:4848b3ed"));
    }

    #[test]
    fn missing_fields_are_none() {
        let info = parse(r#"{"streams": [{"codec_type": "data"}], "format": {}}"#).unwrap();
        assert_eq!(info.duration, None);
        assert_eq!(info.streams[0].kind, StreamKind::Other);
    }
}
