use super::containers::Container;
use super::convert::map;
use super::os_args;
use super::presets::AudioCodec;
use super::probe::{MediaInfo, Stream};
use crate::image::options::select;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::operations::{OptionField, OptionValues};
use std::ffi::OsString;

const BITRATE: &str = "bitrate";
const SAMPLE_RATE: &str = "sampleRate";
const SAMPLE_RATES: [(&str, &str); 3] = [
    ("original", "Original"),
    ("48000", "48 kHz"),
    ("44100", "44.1 kHz"),
];
pub(crate) const COVER_OUTPUTS: [Format; 3] = [Format::Mp3, Format::M4a, Format::Flac];
const COVER_CODECS: [&str; 2] = ["mjpeg", "png"];

/// The CONV-AUD outputs.
pub const OUTPUTS: [Format; 8] = [
    Format::Mp3,
    Format::M4a,
    Format::Wav,
    Format::Flac,
    Format::Ogg,
    Format::Opus,
    Format::Aiff,
    Format::Wma,
];

/// Bitrate choices in kbps and the default, for lossy outputs.
fn bitrates(output: Format) -> Option<(&'static [u32], u32)> {
    match output {
        Format::Opus => Some((&[64, 96, 128, 160, 192, 256], 128)),
        // libvorbis cannot encode mono audio much above 200 kbps.
        Format::Ogg => Some((&[64, 96, 128, 160, 192], 192)),
        Format::Mp3 | Format::M4a | Format::Wma => Some((&[64, 96, 128, 160, 192, 256, 320], 192)),
        _ => None,
    }
}

/// Bitrate for lossy outputs and sample rate for all but Opus, which always encodes at 48 kHz.
pub fn fields(output: Format) -> Vec<OptionField> {
    let mut fields = Vec::new();
    if let Some((choices, default)) = bitrates(output) {
        let choices: Vec<_> = choices
            .iter()
            .map(|kbps| (kbps.to_string(), format!("{kbps} kbps")))
            .collect();
        let choices: Vec<_> = choices
            .iter()
            .map(|(value, label)| (value.as_str(), label.as_str()))
            .collect();
        fields.push(select(BITRATE, "Bitrate", &choices, &default.to_string()));
    }
    if output != Format::Opus {
        fields.push(select(
            SAMPLE_RATE,
            "Sample rate",
            &SAMPLE_RATES,
            "original",
        ));
    }
    fields
}

/// Re-encodes the first audio stream for `output`, keeping tags and cover art when `keep_metadata` is on.
pub fn args(
    info: &MediaInfo,
    from: Format,
    output: Format,
    options: &OptionValues,
    keep_metadata: bool,
) -> Result<Vec<OsString>, OpError> {
    let rate = options.text(SAMPLE_RATE).filter(|rate| *rate != "original");
    let rate = rate.filter(|_| output != Format::Opus);
    let encode = |codec, source: &Stream| {
        let mut args = encoder(codec, source, kbps(options, output));
        if let Some(rate) = rate {
            args.extend(os_args(&["-ar", rate]));
        }
        args
    };
    streams(info, from, output, encode, keep_metadata)
}
/// Like [`args`] at an average of `kbps` and the source's sample rate, for lossy outputs.
pub(crate) fn average_args(
    info: &MediaInfo,
    from: Format,
    output: Format,
    kbps: u32,
    keep_metadata: bool,
) -> Result<Vec<OsString>, OpError> {
    let encode = |codec: AudioCodec, _: &Stream| codec.average_args(kbps);
    streams(info, from, output, encode, keep_metadata)
}
/// The highest bitrate in kbps offered for a lossy `output`.
pub(crate) fn max_kbps(output: Format) -> Option<u32> {
    bitrates(output).and_then(|(choices, _)| choices.last().copied())
}
fn streams(
    info: &MediaInfo,
    from: Format,
    output: Format,
    encode: impl FnOnce(AudioCodec, &Stream) -> Vec<OsString>,
    keep_metadata: bool,
) -> Result<Vec<OsString>, OpError> {
    let container = Container::of(output).ok_or(OpError::Unsupported)?;
    let audio = info.audio().ok_or(OpError::Unsupported)?;
    let mut args = map(audio);
    args.extend(encode(container.audio, audio));
    if !keep_metadata {
        args.extend(os_args(&["-map_metadata", "-1"]));
    } else {
        if matches!(from, Format::Ogg | Format::Opus) {
            // Ogg keeps its tags on the stream; other containers need them as file tags.
            args.extend(os_args(&["-map_metadata", &format!("0:s:{}", audio.index)]));
        }
        let cover = info
            .cover()
            .filter(|cover| COVER_CODECS.contains(&cover.codec.as_str()));
        if let Some(cover) = cover.filter(|_| COVER_OUTPUTS.contains(&output)) {
            args.extend(map(cover));
            args.extend(os_args(&[
                "-c:v",
                "copy",
                "-disposition:v:0",
                "attached_pic",
            ]));
        }
    }
    args.extend(os_args(&["-f", container.muxer]));
    Ok(args)
}

fn kbps(options: &OptionValues, output: Format) -> u32 {
    let Some((choices, default)) = bitrates(output) else {
        return 0;
    };
    options
        .text(BITRATE)
        .and_then(|text| text.parse().ok())
        .filter(|kbps| choices.contains(kbps))
        .unwrap_or(default)
}

/// PCM outputs keep 24-bit depth from lossless sources instead of truncating to 16 bits.
fn encoder(codec: AudioCodec, source: &Stream, kbps: u32) -> Vec<OsString> {
    let deep = source.bits.is_some_and(|bits| bits > 16);
    match codec {
        AudioCodec::PcmLe if deep => os_args(&["-c:a", "pcm_s24le"]),
        AudioCodec::PcmBe if deep => os_args(&["-c:a", "pcm_s24be"]),
        _ => codec.args(kbps),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::probe::StreamKind;
    use mikasa_core::operations::OptionValue;

    fn stream(index: usize, kind: StreamKind, codec: &str, bits: Option<u32>) -> Stream {
        Stream {
            index,
            kind,
            codec: codec.into(),
            width: None,
            height: None,
            bits,
            sample_rate: None,
            channels: None,
            ..Stream::default()
        }
    }

    fn tagged_mp3() -> MediaInfo {
        MediaInfo {
            duration: Some(1.0),
            streams: vec![
                stream(0, StreamKind::Audio, "mp3", None),
                stream(1, StreamKind::Cover, "mjpeg", None),
            ],
        }
    }

    fn joined(info: &MediaInfo, from: Format, to: Format, options: &OptionValues) -> String {
        let args = args(info, from, to, options, true).unwrap();
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        args.join(" ")
    }

    #[test]
    fn lossy_outputs_take_a_bitrate_and_opus_has_no_sample_rate() {
        for output in OUTPUTS {
            let lossy = !Container::of(output).unwrap().audio.is_lossless();
            let keys: Vec<_> = fields(output).into_iter().map(|field| field.key).collect();
            assert_eq!(keys.contains(&BITRATE.to_string()), lossy, "{output:?}");
            let rate = keys.contains(&SAMPLE_RATE.to_string());
            assert_eq!(rate, output != Format::Opus, "{output:?}");
        }
        let opus = &fields(Format::Opus)[0];
        assert_eq!(opus.default, Some(OptionValue::Text("128".into())));
        let mp3 = &fields(Format::Mp3)[0];
        assert_eq!(mp3.default, Some(OptionValue::Text("192".into())));
    }

    #[test]
    fn defaults_encode_at_the_default_bitrate_and_keep_the_cover() {
        let options = OptionValues::default();
        assert_eq!(
            joined(&tagged_mp3(), Format::Mp3, Format::M4a, &options),
            "-map 0:0 -c:a aac -b:a 192k -map 0:1 -c:v copy -disposition:v:0 attached_pic -f ipod"
        );
        let ogg = joined(&tagged_mp3(), Format::Mp3, Format::Ogg, &options);
        assert_eq!(ogg, "-map 0:0 -c:a libvorbis -b:a 192k -f ogg");
    }

    #[test]
    fn bitrate_and_sample_rate_come_from_the_options() {
        let mut options = OptionValues::default();
        options.insert(BITRATE, OptionValue::Text("320".into()));
        options.insert(SAMPLE_RATE, OptionValue::Text("48000".into()));
        let wma = joined(&tagged_mp3(), Format::Mp3, Format::Wma, &options);
        assert_eq!(wma, "-map 0:0 -c:a wmav2 -b:a 320k -ar 48000 -f asf");
        let opus = joined(&tagged_mp3(), Format::Mp3, Format::Opus, &options);
        assert_eq!(opus, "-map 0:0 -c:a libopus -b:a 128k -f opus");
    }

    #[test]
    fn pcm_keeps_24_bit_sources_deep() {
        let flac = MediaInfo {
            duration: None,
            streams: vec![stream(0, StreamKind::Audio, "flac", Some(24))],
        };
        let options = OptionValues::default();
        let wav = joined(&flac, Format::Flac, Format::Wav, &options);
        assert_eq!(wav, "-map 0:0 -c:a pcm_s24le -f wav");
        let aiff = joined(&tagged_mp3(), Format::Mp3, Format::Aiff, &options);
        assert_eq!(aiff, "-map 0:0 -c:a pcm_s16be -f aiff");
    }

    #[test]
    fn ogg_tags_move_to_the_file_and_the_setting_drops_all_metadata() {
        let ogg = MediaInfo {
            duration: None,
            streams: vec![stream(0, StreamKind::Audio, "vorbis", None)],
        };
        let options = OptionValues::default();
        let mp3 = joined(&ogg, Format::Ogg, Format::Mp3, &options);
        assert!(mp3.contains("-map_metadata 0:s:0"), "{mp3}");
        let args = args(&tagged_mp3(), Format::Mp3, Format::Flac, &options, false).unwrap();
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        assert_eq!(
            args.join(" "),
            "-map 0:0 -c:a flac -map_metadata -1 -f flac"
        );
    }
}
