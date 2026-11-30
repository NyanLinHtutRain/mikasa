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

#[derive(Debug, Clone, PartialEq)]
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    /// A still picture attached as cover art.
    Cover,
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
    let args: Vec<OsString> = vec![
        "-v".into(),
        "error".into(),
        "-print_format".into(),
        "json".into(),
        "-show_format".into(),
        "-show_streams".into(),
        input.into(),
    ];
    let mut json = String::new();
    let mut collect = |line: &str| {
        json.push_str(line);
        json.push('\n');
    };
    sidecars
        .run(Tool::Ffprobe, &args, cancel, Some(&mut collect))
        .await?;
    parse(&json).map_err(|error| OpError::EngineFailed {
        engine: Tool::Ffprobe.name().into(),
        details: error.to_string(),
    })
}

fn parse(json: &str) -> serde_json::Result<MediaInfo> {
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
    #[serde(default)]
    disposition: Disposition,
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
    fn missing_fields_are_none() {
        let info = parse(r#"{"streams": [{"codec_type": "data"}], "format": {}}"#).unwrap();
        assert_eq!(info.duration, None);
        assert_eq!(info.streams[0].kind, StreamKind::Other);
    }
}
