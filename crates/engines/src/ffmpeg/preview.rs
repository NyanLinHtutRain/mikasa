//! Preview copies for the editors: proxies the webview can play, waveform peaks and video frames.
use super::os_args;
use super::presets::{AudioCodec, VideoCodec, scale_filter};
use super::probe::{self, MediaInfo};
use super::tools::snapshot::Still;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::operations::Platform;
use mikasa_core::sidecar::Sidecars;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::Path;
use tokio_util::sync::CancellationToken;

const PROXY_LINES: u32 = 360;
/// Peaks per waveform, enough for a full-width timeline.
pub const PEAKS: usize = 1000;
const WAVEFORM_RATE: &str = "4000";

/// The format the system webview plays: MP4 H.264 on macOS and Windows, WebM on Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proxy {
    Mp4,
    Webm,
}

impl Proxy {
    pub fn for_platform(platform: Platform) -> Self {
        match platform {
            Platform::Linux => Proxy::Webm,
            Platform::Macos | Platform::Windows => Proxy::Mp4,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Proxy::Mp4 => "mp4",
            Proxy::Webm => "webm",
        }
    }

    /// Whether the webview can play a `format` file with these streams as it is.
    pub fn plays(self, format: Format, info: &MediaInfo) -> bool {
        let (formats, video, audio): (&[Format], &[&str], &[&str]) = match self {
            Proxy::Mp4 => (
                &[Format::Mp4, Format::M4a, Format::Mp3],
                &["h264"],
                &["aac", "mp3"],
            ),
            Proxy::Webm => (
                &[Format::Webm, Format::Ogg, Format::Opus],
                &["vp8", "vp9"],
                &["opus", "vorbis"],
            ),
        };
        let fits = |stream: Option<&super::probe::Stream>, codecs: &[&str]| {
            stream.is_none_or(|stream| codecs.contains(&stream.codec.as_str()))
        };
        formats.contains(&format) && fits(info.video(), video) && fits(info.audio(), audio)
    }

    fn codecs(self) -> (VideoCodec, AudioCodec, u32, &'static str) {
        match self {
            Proxy::Mp4 => (VideoCodec::H264, AudioCodec::Aac, 96, "mp4"),
            Proxy::Webm => (VideoCodec::Vp9, AudioCodec::Opus, 64, "webm"),
        }
    }

    /// ffmpeg arguments that write a low-resolution copy of the main video and first audio stream.
    pub fn args(self, info: &MediaInfo, input: &Path, output: &Path) -> Vec<OsString> {
        let (video_codec, audio_codec, kbps, muxer) = self.codecs();
        let mut args = os_args(&["-i"]);
        args.push(input.into());
        if let Some(video) = info.video() {
            args.extend(os_args(&["-map", &format!("0:{}", video.index)]));
            args.extend(os_args(&["-vf", &scale_filter(Some(PROXY_LINES))]));
            args.extend(video_codec.preview_args());
        }
        if let Some(audio) = info.audio() {
            args.extend(os_args(&["-map", &format!("0:{}", audio.index)]));
            args.extend(audio_codec.args(kbps));
        }
        if self == Proxy::Mp4 {
            args.extend(os_args(&["-movflags", "+faststart"]));
        }
        args.extend(os_args(&["-f", muxer]));
        args.push(output.into());
        args
    }
}

/// Writes the peak levels (0 to 1) of the first audio stream of `input` to `output` as a JSON list.
pub async fn write_waveform(
    sidecars: &Sidecars,
    input: &Path,
    output: &Path,
    cancel: &CancellationToken,
) -> Result<(), OpError> {
    let scratch = tempfile::Builder::new()
        .suffix(".raw")
        .tempfile_in(output.parent().unwrap_or(Path::new(".")))?
        .into_temp_path();
    let mut args = os_args(&["-i"]);
    args.push(input.into());
    args.extend(os_args(&[
        "-map",
        "0:a:0",
        "-ac",
        "1",
        "-ar",
        WAVEFORM_RATE,
        "-c:a",
        "pcm_s16le",
        "-f",
        "s16le",
    ]));
    args.push(scratch.to_path_buf().into());
    super::run(sidecars, &args, None, cancel, |_| {}).await?;
    let samples = fs::metadata(&scratch)?.len() / 2;
    let peaks = peaks(BufReader::new(File::open(&scratch)?), samples)?;
    fs::write(output, json(&peaks)?)?;
    Ok(())
}

/// Writes the frame halfway through the main video of `input` to `output` as PNG, to draw a crop on.
pub async fn write_frame(
    sidecars: &Sidecars,
    input: &Path,
    output: &Path,
    cancel: &CancellationToken,
) -> Result<(), OpError> {
    let info = probe::probe(sidecars, input, cancel).await?;
    let video = info.video().ok_or(OpError::Unsupported)?;
    let middle = (info.duration.unwrap_or(0.0) / 2.0).to_string();
    let still = Still {
        input,
        video,
        format: Format::Png,
        output,
    };
    let seek = ["-ss", middle.as_str()];
    if still
        .write(sidecars, cancel, &seek, &["-frames:v", "1"])
        .await?
    {
        Ok(())
    } else {
        Err(OpError::Unsupported)
    }
}

/// Reads a waveform `write_waveform` wrote.
pub fn read_waveform(path: &Path) -> Result<Vec<f32>, OpError> {
    serde_json::from_slice(&fs::read(path)?).map_err(|error| OpError::Io(error.into()))
}

fn json(peaks: &[f32]) -> io::Result<Vec<u8>> {
    let rounded: Vec<f32> = peaks
        .iter()
        .map(|peak| (peak * 1000.0).round() / 1000.0)
        .collect();
    Ok(serde_json::to_vec(&rounded)?)
}

/// The loudest of each of `PEAKS` equal slices of `samples` 16-bit little-endian samples.
fn peaks(mut reader: impl Read, samples: u64) -> io::Result<Vec<f32>> {
    let per_peak = samples.div_ceil(PEAKS as u64).max(1);
    let mut peaks = Vec::with_capacity(PEAKS);
    let mut loudest = 0u16;
    let mut sample = [0u8; 2];
    for done in 1..=samples {
        reader.read_exact(&mut sample)?;
        loudest = loudest.max(i16::from_le_bytes(sample).unsigned_abs());
        if done % per_peak == 0 || done == samples {
            peaks.push(f32::from(loudest) / 32768.0);
            loudest = 0;
        }
    }
    Ok(peaks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::probe::{Stream, StreamKind};

    fn stream(kind: StreamKind, codec: &str) -> Stream {
        Stream {
            index: 0,
            kind,
            codec: codec.into(),
            width: None,
            height: None,
            bits: None,
            sample_rate: None,
            channels: None,
            ..Stream::default()
        }
    }

    fn info(streams: Vec<Stream>) -> MediaInfo {
        MediaInfo {
            duration: Some(1.0),
            streams,
        }
    }

    #[test]
    fn the_webview_plays_only_its_own_formats_and_codecs() {
        let h264 = info(vec![
            stream(StreamKind::Video, "h264"),
            stream(StreamKind::Audio, "aac"),
        ]);
        let hevc = info(vec![stream(StreamKind::Video, "hevc")]);
        let vp9 = info(vec![
            stream(StreamKind::Video, "vp9"),
            stream(StreamKind::Audio, "opus"),
        ]);
        assert!(Proxy::Mp4.plays(Format::Mp4, &h264));
        assert!(!Proxy::Mp4.plays(Format::Mkv, &h264));
        assert!(!Proxy::Mp4.plays(Format::Mp4, &hevc));
        assert!(!Proxy::Webm.plays(Format::Mp4, &h264));
        assert!(Proxy::Webm.plays(Format::Webm, &vp9));
        let mp3 = info(vec![
            stream(StreamKind::Audio, "mp3"),
            stream(StreamKind::Cover, "mjpeg"),
        ]);
        assert!(Proxy::Mp4.plays(Format::Mp3, &mp3));
        assert_eq!(Proxy::for_platform(Platform::Linux), Proxy::Webm);
        assert_eq!(Proxy::for_platform(Platform::Windows).extension(), "mp4");
    }

    #[test]
    fn proxies_map_the_main_streams_at_low_resolution() {
        let mut streams = vec![
            stream(StreamKind::Audio, "flac"),
            stream(StreamKind::Video, "prores"),
        ];
        streams[1].index = 1;
        let args = Proxy::Mp4.args(&info(streams), Path::new("in.mov"), Path::new("out.tmp"));
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        let args = args.join(" ");
        assert!(args.starts_with("-i in.mov -map 0:1 -vf scale="), "{args}");
        assert!(args.contains("360"));
        assert!(args.contains("-map 0:0 -c:a aac -b:a 96k"));
        assert!(args.ends_with("-movflags +faststart -f mp4 out.tmp"));
    }

    #[test]
    fn peaks_are_the_loudest_sample_of_each_slice() {
        let samples: Vec<i16> = (0..2500)
            .map(|i| if i == 1200 { -16384 } else { 1 })
            .collect();
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let slices = peaks(bytes.as_slice(), samples.len() as u64).unwrap();
        assert_eq!(slices.len(), 834);
        assert_eq!(slices[400], 0.5);
        assert_eq!(slices.iter().filter(|peak| **peak > 0.1).count(), 1);
        assert!(peaks(&[][..], 0).unwrap().is_empty());
        let few = peaks(&[0, 64, 0, 0][..], 2).unwrap();
        assert_eq!(few, [0.5, 0.0]);
    }
}
