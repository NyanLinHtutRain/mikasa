use super::Edit;
use crate::ffmpeg::probe::MediaInfo;
use crate::image::options::select;
use mikasa_core::errors::OpError;
use mikasa_core::operations::{OptionField, OptionValues};

const CHANGE: &str = "channels";
const MONO: &str = "mono";
const STEREO: &str = "stereo";
const SWAP: &str = "swap";

pub(super) fn fields() -> Vec<OptionField> {
    let choices = [
        (MONO, "Stereo to mono"),
        (STEREO, "Mono to stereo"),
        (SWAP, "Swap left and right"),
    ];
    vec![select(CHANGE, "Change", &choices, MONO)]
}

/// Mixes stereo down to mono, copies mono to both sides, or swaps the sides.
pub(super) fn edit(info: &MediaInfo, options: &OptionValues) -> Result<Edit, OpError> {
    let (needs, filter, suffix, message) = match options.text(CHANGE) {
        Some(STEREO) => (
            1,
            "pan=stereo|c0=c0|c1=c0",
            "stereo",
            "Mono to stereo needs a mono file.",
        ),
        Some(SWAP) => (
            2,
            "pan=stereo|c0=c1|c1=c0",
            "swapped",
            "Swapping left and right needs a stereo file.",
        ),
        _ => (
            2,
            "pan=mono|c0=0.5*c0+0.5*c1",
            "mono",
            "Stereo to mono needs a stereo file.",
        ),
    };
    let channels = info.audio().ok_or(OpError::Unsupported)?.channels;
    if channels != Some(needs) {
        return Err(OpError::InvalidOptions(message.into()));
    }
    Ok(Edit {
        filter: filter.into(),
        part: None,
        speed: 1.0,
        suffix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::probe::{Stream, StreamKind};
    use mikasa_core::operations::OptionValue;

    fn change(to: &str, channels: u32) -> Result<Edit, OpError> {
        let info = MediaInfo {
            duration: Some(1.0),
            streams: vec![Stream {
                index: 0,
                kind: StreamKind::Audio,
                codec: "mp3".into(),
                width: None,
                height: None,
                bits: None,
                sample_rate: Some(44_100),
                channels: Some(channels),
                ..Stream::default()
            }],
        };
        let mut options = OptionValues::default();
        options.insert(CHANGE, OptionValue::Text(to.into()));
        edit(&info, &options)
    }

    #[test]
    fn each_change_needs_the_matching_channel_count() {
        assert_eq!(change(MONO, 2).unwrap().suffix, "mono");
        assert_eq!(change(STEREO, 1).unwrap().suffix, "stereo");
        assert_eq!(change(SWAP, 2).unwrap().filter, "pan=stereo|c0=c1|c1=c0");
        for (to, channels) in [(MONO, 1), (STEREO, 2), (SWAP, 1), (MONO, 6)] {
            let result = change(to, channels);
            assert!(matches!(result, Err(OpError::InvalidOptions(_))), "{to}");
        }
    }
}
