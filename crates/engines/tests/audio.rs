mod common;
#[path = "audio/compress.rs"]
mod compress;
#[path = "common/jobs.rs"]
mod jobs;
#[path = "common/media.rs"]
mod media;
#[path = "audio/metadata.rs"]
mod metadata;
#[path = "audio/tools.rs"]
mod tools;

use media::{args, convert, entries, ffmpeg, probe, titles};
use mikasa_core::catalog::Format;
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use mikasa_engines::ffmpeg::containers::Container;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const OUTPUTS: [Format; 8] = [
    Format::Mp3,
    Format::M4a,
    Format::Wav,
    Format::Flac,
    Format::Ogg,
    Format::Opus,
    Format::Aiff,
    Format::Wma,
];
const COVER_OUTPUTS: [Format; 3] = [Format::Mp3, Format::M4a, Format::Flac];
const TITLE: &str = "Mikasa song";

fn setup() -> (TempDir, Sidecars) {
    common::sidecars(&[Tool::Ffmpeg, Tool::Ffprobe])
}

/// Writes a one-second stereo tone as 16-bit WAV, or as 24-bit WAV when `deep`.
async fn wav(sidecars: &Sidecars, dir: &Path, deep: bool) -> PathBuf {
    let path = dir.join(if deep { "deep.wav" } else { "tone.wav" });
    let codec = if deep { "pcm_s24le" } else { "pcm_s16le" };
    let mut command = args(&["-f", "lavfi", "-i", "sine=duration=1", "-ac", "2"]);
    command.extend(args(&["-c:a", codec, "-f", "wav"]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

/// Writes a one-second MP3 with a title, an artist and JPEG cover art.
async fn tagged_mp3(sidecars: &Sidecars, dir: &Path) -> PathBuf {
    let cover = dir.join("cover.jpg");
    let mut command = args(&["-f", "lavfi", "-i", "testsrc=size=64x64"]);
    command.extend(args(&["-frames:v", "1", "-f", "image2"]));
    command.push(cover.clone().into());
    ffmpeg(sidecars, command).await;
    let path = dir.join("song.mp3");
    let mut command = args(&["-f", "lavfi", "-i", "sine=duration=1", "-i"]);
    command.push(cover.into());
    command.extend(args(&["-map", "0:a", "-map", "1:v"]));
    command.extend(args(&["-c:a", "libmp3lame", "-c:v", "copy"]));
    command.extend(args(&["-disposition:v:0", "attached_pic"]));
    command.extend(args(&["-metadata", &format!("title={TITLE}")]));
    command.extend(args(&["-metadata", "artist=Mikasa", "-f", "mp3"]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

async fn convert_default(sidecars: &Sidecars, input: &Path, to: Format) -> PathBuf {
    let options = OptionValues::default();
    convert(sidecars, input, to, options, Settings::default()).await
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn wav_and_tagged_mp3_convert_to_every_output() {
    let (dir, sidecars) = setup();
    let wav = wav(&sidecars, dir.path(), false).await;
    let mp3 = tagged_mp3(&sidecars, dir.path()).await;
    for (from, input) in [(Format::Wav, wav), (Format::Mp3, mp3)] {
        for to in OUTPUTS.into_iter().filter(|to| *to != from) {
            let context = format!("{from:?} to {to:?}");
            let output = convert_default(&sidecars, &input, to).await;
            assert_eq!(output.extension().unwrap(), to.extensions()[0], "{context}");
            let info = probe(&sidecars, &output).await;
            let codec = info.audio().map(|stream| stream.codec.as_str());
            let expected = Container::of(to).unwrap().audio.name();
            assert_eq!(codec, Some(expected), "{context}");
            let duration = info.duration.unwrap();
            assert!((duration - 1.0).abs() < 0.2, "{context}: {duration}");
            if from == Format::Mp3 {
                assert_eq!(titles(&sidecars, &output).await, [TITLE], "{context}");
                let cover = COVER_OUTPUTS.contains(&to);
                assert_eq!(info.cover().is_some(), cover, "{context}");
            }
        }
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn bitrate_and_sample_rate_options_apply() {
    let (dir, sidecars) = setup();
    let input = wav(&sidecars, dir.path(), false).await;
    let mut options = OptionValues::default();
    options.insert("bitrate", OptionValue::Text("320".into()));
    options.insert("sampleRate", OptionValue::Text("48000".into()));
    let mp3 = convert(&sidecars, &input, Format::Mp3, options, Settings::default()).await;
    let stream = entries(&sidecars, &mp3, "stream=sample_rate,bit_rate").await;
    assert_eq!(stream, ["48000", "320000"]);
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn lossless_conversions_keep_24_bit_depth() {
    let (dir, sidecars) = setup();
    let input = wav(&sidecars, dir.path(), true).await;
    let flac = convert_default(&sidecars, &input, Format::Flac).await;
    assert_eq!(
        probe(&sidecars, &flac).await.audio().unwrap().bits,
        Some(24)
    );
    let aiff = convert_default(&sidecars, &flac, Format::Aiff).await;
    let codec = probe(&sidecars, &aiff).await.audio().unwrap().codec.clone();
    assert_eq!(codec, "pcm_s24be");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn ogg_tags_carry_over_and_the_setting_drops_metadata() {
    let (dir, sidecars) = setup();
    let mp3 = tagged_mp3(&sidecars, dir.path()).await;
    let ogg = convert_default(&sidecars, &mp3, Format::Ogg).await;
    let m4a = convert_default(&sidecars, &ogg, Format::M4a).await;
    assert_eq!(titles(&sidecars, &m4a).await, [TITLE]);
    let off = Settings {
        keep_metadata: false,
        ..Settings::default()
    };
    let flac = convert(&sidecars, &mp3, Format::Flac, OptionValues::default(), off).await;
    assert!(titles(&sidecars, &flac).await.is_empty());
    assert_eq!(probe(&sidecars, &flac).await.cover(), None);
}
