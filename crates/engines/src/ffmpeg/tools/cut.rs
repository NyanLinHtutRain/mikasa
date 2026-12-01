use crate::ffmpeg::containers::Container;
use crate::ffmpeg::convert::{Encoding, container_args};
use crate::ffmpeg::os_args;
use crate::ffmpeg::presets::{Quality, Resolution};
use crate::ffmpeg::probe::MediaInfo;
use crate::image::options::select;
use mikasa_core::catalog::Format;
use mikasa_core::edit::TimeRange;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionField, OptionValues};
use std::path::Path;

const MODE: &str = "cut";
const EXACT: &str = "exact";
const FAST: &str = "fast";

pub fn field() -> OptionField {
    let modes = [
        (EXACT, "Exact (re-encodes the video)"),
        (FAST, "Fast (at keyframes, no re-encoding)"),
    ];
    select(MODE, "Cut", &modes, EXACT)
}

/// The video's own format when it is a video output, otherwise MP4.
pub fn kept_format(from: Format) -> Format {
    match Container::of(from) {
        Some(container) if container.video.is_some() => from,
        _ => Format::Mp4,
    }
}

/// Writes parts of one video in its own container, or as MP4 when no video output matches it.
pub struct Cut {
    format: Format,
    container: Container,
    encoding: Encoding,
}

impl Cut {
    pub fn new(from: Format, options: &OptionValues) -> Result<Self, OpError> {
        let format = kept_format(from);
        // Exact cuts re-encode audio too: copied audio starts at the keyframe before the cut.
        let fast = options.text(MODE) == Some(FAST);
        Ok(Self {
            format,
            container: Container::of(format).ok_or(OpError::Unsupported)?,
            encoding: Encoding {
                quality: Quality::High,
                resolution: Resolution::Original,
                copy_video: fast,
                copy_audio: fast,
                bitrate: None,
            },
        })
    }

    pub fn format(&self) -> Format {
        self.format
    }

    /// Writes `range` of `input` to `output`, reporting the share of the range done.
    pub async fn write(
        &self,
        ctx: &JobContext,
        input: &Path,
        info: &MediaInfo,
        range: TimeRange,
        output: &Path,
        report: impl FnMut(f32) + Send,
    ) -> Result<(), OpError> {
        let length = range.end - range.start;
        let mut args = os_args(&[
            "-ss",
            &range.start.to_string(),
            "-t",
            &length.to_string(),
            "-i",
        ]);
        args.push(input.into());
        let keep_metadata = ctx.settings().keep_metadata;
        args.extend(container_args(
            info,
            self.container,
            self.encoding,
            keep_metadata,
        )?);
        args.push(output.into());
        crate::ffmpeg::run(
            ctx.sidecars(),
            &args,
            Some(length),
            ctx.cancel_token(),
            report,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mikasa_core::operations::OptionValue;

    fn fast() -> OptionValues {
        let mut options = OptionValues::default();
        options.insert(MODE, OptionValue::Text(FAST.into()));
        options
    }

    #[test]
    fn keeps_video_containers_and_writes_others_as_mp4() {
        let options = OptionValues::default();
        assert_eq!(
            Cut::new(Format::Mkv, &options).unwrap().format(),
            Format::Mkv
        );
        assert_eq!(
            Cut::new(Format::Webm, &options).unwrap().format(),
            Format::Webm
        );
        assert_eq!(
            Cut::new(Format::Flv, &options).unwrap().format(),
            Format::Mp4
        );
        assert_eq!(
            Cut::new(Format::Mpeg, &options).unwrap().format(),
            Format::Mp4
        );
    }

    #[test]
    fn only_fast_mode_copies_streams() {
        let exact = Cut::new(Format::Mp4, &OptionValues::default()).unwrap();
        assert!(!exact.encoding.copy_video && !exact.encoding.copy_audio);
        let fast = Cut::new(Format::Mp4, &fast()).unwrap();
        assert!(fast.encoding.copy_video && fast.encoding.copy_audio);
    }
}
