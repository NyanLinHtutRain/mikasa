use super::os_args;
use crate::image::options::select;
use mikasa_core::catalog::Format;
use mikasa_core::operations::{OptionField, OptionValues};
use std::ffi::OsString;

const PRESET: &str = "preset";
const RESOLUTION: &str = "resolution";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Small,
    Balanced,
    High,
}

impl Quality {
    /// The chosen preset; Balanced when none is set.
    pub fn from_options(options: &OptionValues) -> Self {
        match options.text(PRESET) {
            Some("small") => Quality::Small,
            Some("high") => Quality::High,
            _ => Quality::Balanced,
        }
    }

    pub fn field() -> OptionField {
        let choices = [
            ("small", "Small file"),
            ("balanced", "Balanced"),
            ("high", "High quality"),
        ];
        select(PRESET, "Quality", &choices, "balanced")
    }

    fn pick<T>(self, small: T, balanced: T, high: T) -> T {
        match self {
            Quality::Small => small,
            Quality::Balanced => balanced,
            Quality::High => high,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Original,
    P2160,
    P1080,
    P720,
    P480,
}

impl Resolution {
    const CHOICES: [(&str, &str); 5] = [
        ("original", "Original"),
        ("2160", "2160p"),
        ("1080", "1080p"),
        ("720", "720p"),
        ("480", "480p"),
    ];

    pub fn from_options(options: &OptionValues) -> Self {
        match options.text(RESOLUTION) {
            Some("2160") => Resolution::P2160,
            Some("1080") => Resolution::P1080,
            Some("720") => Resolution::P720,
            Some("480") => Resolution::P480,
            _ => Resolution::Original,
        }
    }

    pub fn field() -> OptionField {
        select(RESOLUTION, "Resolution", &Self::CHOICES, "original")
    }

    fn lines(self) -> Option<u32> {
        match self {
            Resolution::Original => None,
            Resolution::P2160 => Some(2160),
            Resolution::P1080 => Some(1080),
            Resolution::P720 => Some(720),
            Resolution::P480 => Some(480),
        }
    }

    /// A scale filter that fits the shorter side to the chosen lines, never enlarges, and keeps sides even.
    pub fn filter(self) -> String {
        scale_filter(self.lines())
    }
}

pub(crate) fn scale_filter(lines: Option<u32>) -> String {
    match lines {
        None => "scale=trunc(iw/2)*2:trunc(ih/2)*2".into(),
        Some(lines) => format!(
            "scale=w='if(gt(iw,ih),-2,min(trunc(iw/2)*2,{lines}))':h='if(gt(iw,ih),min(trunc(ih/2)*2,{lines}),-2)'"
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    H265,
    Vp9,
    Mpeg4,
    Wmv2,
}

impl VideoCodec {
    /// ffprobe's `codec_name` for streams this codec writes.
    pub fn name(self) -> &'static str {
        match self {
            VideoCodec::H264 => "h264",
            VideoCodec::H265 => "hevc",
            VideoCodec::Vp9 => "vp9",
            VideoCodec::Mpeg4 => "mpeg4",
            VideoCodec::Wmv2 => "wmv2",
        }
    }

    /// Encoder arguments for the video stream at `quality`.
    pub fn args(self, quality: Quality) -> Vec<OsString> {
        let mut args = match self {
            VideoCodec::H264 => {
                let crf = quality.pick("28", "23", "18");
                os_args(&["-c:v", "libx264", "-preset", "medium", "-crf", crf])
            }
            VideoCodec::H265 => {
                let crf = quality.pick("30", "26", "22");
                os_args(&["-c:v", "libx265", "-preset", "medium", "-crf", crf])
            }
            VideoCodec::Vp9 => {
                let crf = quality.pick("40", "32", "24");
                os_args(&[
                    "-c:v",
                    "libvpx-vp9",
                    "-crf",
                    crf,
                    "-b:v",
                    "0",
                    "-deadline",
                    "good",
                    "-cpu-used",
                    "4",
                    "-row-mt",
                    "1",
                ])
            }
            VideoCodec::Mpeg4 | VideoCodec::Wmv2 => {
                let encoder = if self == VideoCodec::Mpeg4 {
                    "mpeg4"
                } else {
                    "wmv2"
                };
                os_args(&["-c:v", encoder, "-q:v", quality.pick("8", "5", "2")])
            }
        };
        args.extend(self.common_args());
        args
    }
    /// Encoder arguments for an average of `kbps`, as two-pass encoding to a target size uses.
    pub fn bitrate_args(self, kbps: u32) -> Vec<OsString> {
        let encoder = match self {
            VideoCodec::H264 => "libx264",
            VideoCodec::H265 => "libx265",
            VideoCodec::Vp9 => "libvpx-vp9",
            VideoCodec::Mpeg4 => "mpeg4",
            VideoCodec::Wmv2 => "wmv2",
        };
        let mut args = os_args(&["-c:v", encoder, "-b:v", &format!("{kbps}k")]);
        args.extend(self.common_args());
        args
    }
    /// Apple players need the `hvc1` tag to play H.265.
    fn common_args(self) -> Vec<OsString> {
        let mut args = Vec::new();
        if self == VideoCodec::H265 {
            args.extend(os_args(&[
                "-x265-params",
                "log-level=error",
                "-tag:v",
                "hvc1",
            ]));
        }
        args.extend(os_args(&["-pix_fmt", "yuv420p"]));
        args
    }
    /// Fast, low-quality encoder arguments for the media editor's preview copies.
    pub fn preview_args(self) -> Vec<OsString> {
        let mut args = match self {
            VideoCodec::H264 => os_args(&["-c:v", "libx264", "-preset", "veryfast", "-crf", "30"]),
            VideoCodec::Vp9 => os_args(&[
                "-c:v",
                "libvpx-vp9",
                "-crf",
                "40",
                "-b:v",
                "0",
                "-deadline",
                "realtime",
                "-cpu-used",
                "8",
                "-row-mt",
                "1",
            ]),
            _ => return self.args(Quality::Small),
        };
        args.extend(os_args(&["-pix_fmt", "yuv420p"]));
        args
    }
}

/// Encoder arguments for one video frame saved as JPG or, for any other format, PNG.
pub fn still_args(format: Format) -> Vec<OsString> {
    match format {
        Format::Jpg => os_args(&["-c:v", "mjpeg", "-q:v", "2", "-pix_fmt", "yuvj420p"]),
        _ => os_args(&["-c:v", "png"]),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec {
    Aac,
    Mp3,
    Opus,
    Vorbis,
    Flac,
    Alac,
    PcmLe,
    PcmBe,
    Wma,
}

impl AudioCodec {
    /// ffprobe's `codec_name` for streams this codec writes.
    pub fn name(self) -> &'static str {
        match self {
            AudioCodec::Aac => "aac",
            AudioCodec::Mp3 => "mp3",
            AudioCodec::Opus => "opus",
            AudioCodec::Vorbis => "vorbis",
            AudioCodec::Flac => "flac",
            AudioCodec::Alac => "alac",
            AudioCodec::PcmLe => "pcm_s16le",
            AudioCodec::PcmBe => "pcm_s16be",
            AudioCodec::Wma => "wmav2",
        }
    }

    pub fn is_lossless(self) -> bool {
        matches!(
            self,
            AudioCodec::Flac | AudioCodec::Alac | AudioCodec::PcmLe | AudioCodec::PcmBe
        )
    }

    /// Bitrate in kbps for `quality`; High matches the CONV-AUD defaults.
    pub fn preset_kbps(self, quality: Quality) -> u32 {
        match self {
            AudioCodec::Opus => quality.pick(64, 96, 128),
            _ => quality.pick(96, 128, 192),
        }
    }

    /// The lowest bitrate in kbps that encodes stereo audio at 44.1 and 48 kHz.
    pub fn min_kbps(self) -> u32 {
        match self {
            AudioCodec::Opus => 24,
            AudioCodec::Vorbis => 48,
            _ => 32,
        }
    }
    /// Like [`AudioCodec::args`], with MP3 at an average bitrate instead of fixed bitrate steps.
    pub fn average_args(self, kbps: u32) -> Vec<OsString> {
        let mut args = self.args(kbps);
        if self == AudioCodec::Mp3 {
            args.extend(os_args(&["-abr", "1"]));
        }
        args
    }
    /// Encoder arguments for the audio stream; lossless codecs ignore `kbps`.
    pub fn args(self, kbps: u32) -> Vec<OsString> {
        let encoder = match self {
            AudioCodec::Aac => "aac",
            AudioCodec::Mp3 => "libmp3lame",
            AudioCodec::Opus => "libopus",
            AudioCodec::Vorbis => "libvorbis",
            AudioCodec::Wma => "wmav2",
            AudioCodec::Flac | AudioCodec::Alac | AudioCodec::PcmLe | AudioCodec::PcmBe => {
                self.name()
            }
        };
        let mut args = os_args(&["-c:a", encoder]);
        if !self.is_lossless() {
            args.extend(os_args(&["-b:a", &format!("{kbps}k")]));
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mikasa_core::operations::OptionValue;

    fn options(key: &str, value: &str) -> OptionValues {
        let mut options = OptionValues::default();
        options.insert(key, OptionValue::Text(value.into()));
        options
    }

    fn joined(args: Vec<OsString>) -> String {
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        args.join(" ")
    }

    #[test]
    fn presets_are_read_from_options_with_balanced_and_original_by_default() {
        assert_eq!(
            Quality::from_options(&options(PRESET, "small")),
            Quality::Small
        );
        assert_eq!(
            Quality::from_options(&options(PRESET, "high")),
            Quality::High
        );
        assert_eq!(
            Quality::from_options(&OptionValues::default()),
            Quality::Balanced
        );
        assert_eq!(
            Quality::from_options(&options(PRESET, "huge")),
            Quality::Balanced
        );
        assert_eq!(
            Resolution::from_options(&options(RESOLUTION, "720")),
            Resolution::P720
        );
        assert_eq!(
            Resolution::from_options(&OptionValues::default()),
            Resolution::Original
        );
    }

    #[test]
    fn fields_default_to_balanced_and_original() {
        assert_eq!(
            Quality::field().default,
            Some(OptionValue::Text("balanced".into()))
        );
        assert_eq!(
            Resolution::field().default,
            Some(OptionValue::Text("original".into()))
        );
    }

    #[test]
    fn video_quality_sets_the_encoder_level() {
        let small = joined(VideoCodec::H264.args(Quality::Small));
        let high = joined(VideoCodec::H264.args(Quality::High));
        assert_eq!(
            small,
            "-c:v libx264 -preset medium -crf 28 -pix_fmt yuv420p"
        );
        assert!(high.contains("-crf 18"));
        assert!(joined(VideoCodec::Vp9.args(Quality::Balanced)).contains("-crf 32 -b:v 0"));
        assert!(joined(VideoCodec::Wmv2.args(Quality::High)).starts_with("-c:v wmv2 -q:v 2"));
    }
    #[test]
    fn bitrate_args_set_an_average_and_tag_h265_for_apple_players() {
        assert_eq!(
            joined(VideoCodec::H264.bitrate_args(500)),
            "-c:v libx264 -b:v 500k -pix_fmt yuv420p"
        );
        assert!(joined(VideoCodec::H265.bitrate_args(500)).contains("-tag:v hvc1"));
        assert_eq!(
            joined(AudioCodec::Mp3.average_args(150)),
            "-c:a libmp3lame -b:a 150k -abr 1"
        );
        assert_eq!(
            joined(AudioCodec::Aac.average_args(150)),
            "-c:a aac -b:a 150k"
        );
    }

    #[test]
    fn audio_bitrate_follows_quality_and_skips_lossless_codecs() {
        assert_eq!(AudioCodec::Mp3.preset_kbps(Quality::High), 192);
        assert_eq!(AudioCodec::Opus.preset_kbps(Quality::High), 128);
        assert_eq!(AudioCodec::Aac.preset_kbps(Quality::Small), 96);
        assert_eq!(
            joined(AudioCodec::Mp3.args(192)),
            "-c:a libmp3lame -b:a 192k"
        );
        assert_eq!(joined(AudioCodec::Flac.args(192)), "-c:a flac");
        assert_eq!(joined(AudioCodec::PcmBe.args(192)), "-c:a pcm_s16be");
    }

    #[test]
    fn resolution_filter_fits_the_shorter_side_without_enlarging() {
        assert_eq!(
            Resolution::Original.filter(),
            "scale=trunc(iw/2)*2:trunc(ih/2)*2"
        );
        let filter = Resolution::P720.filter();
        assert!(filter.contains("min(trunc(ih/2)*2,720)"));
        assert!(filter.contains("min(trunc(iw/2)*2,720)"));
    }
}
