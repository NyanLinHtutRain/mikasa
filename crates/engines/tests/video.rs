mod common;
#[path = "common/jobs.rs"]
mod jobs;

use mikasa_core::catalog::Format;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use mikasa_engines::ffmpeg::containers::{Action, Container};
use mikasa_engines::ffmpeg::probe::{self, MediaInfo};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const OUTPUTS: [Format; 9] = [
    Format::Mp4,
    Format::Mov,
    Format::Mkv,
    Format::Webm,
    Format::Avi,
    Format::Wmv,
    Format::Gif,
    Format::Mp3,
    Format::M4a,
];
const TITLE: &str = "Mikasa test";

fn args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

fn setup() -> (TempDir, Sidecars) {
    common::sidecars(&[Tool::Ffmpeg, Tool::Ffprobe])
}

/// Writes a one-second 320x240 H.264 clip with a title, as MP4 with AAC or MKV with Opus.
async fn clip(sidecars: &Sidecars, dir: &Path, format: Format) -> PathBuf {
    let (audio, muxer) = match format {
        Format::Mp4 => ("aac", "mp4"),
        _ => ("libopus", "matroska"),
    };
    let path = dir.join(format!("clip.{}", format.extensions()[0]));
    let mut command = args(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=duration=1:size=320x240:rate=10",
        "-f",
        "lavfi",
        "-i",
        "sine=duration=1",
        "-c:v",
        "libx264",
        "-c:a",
        audio,
        "-metadata",
        &format!("title={TITLE}"),
        "-f",
        muxer,
    ]);
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

async fn ffmpeg(sidecars: &Sidecars, command: Vec<OsString>) {
    let cancel = CancellationToken::new();
    mikasa_engines::ffmpeg::run(sidecars, &command, None, &cancel, |_| {})
        .await
        .unwrap();
}

async fn convert(
    sidecars: &Sidecars,
    input: &Path,
    to: Format,
    options: OptionValues,
    settings: Settings,
) -> PathBuf {
    let operation = format!("convert.{}", to.id());
    let job = jobs::run(sidecars.clone(), &operation, &[input], options, settings)
        .await
        .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{operation}: {:?}", job.error);
    job.output.unwrap().files.remove(0)
}

async fn probe(sidecars: &Sidecars, path: &Path) -> MediaInfo {
    probe::probe(sidecars, path, &CancellationToken::new())
        .await
        .unwrap()
}

fn codec(info: &MediaInfo, video: bool) -> Option<&str> {
    let stream = if video { info.video() } else { info.audio() };
    stream.map(|stream| stream.codec.as_str())
}

/// The codec a container ends up with for a source stream of `codec`.
fn expected<C>(
    action: Action<C>,
    codec: &'static str,
    name: impl Fn(C) -> &'static str,
) -> &'static str {
    match action {
        Action::Copy => codec,
        Action::Encode(encoded) => name(encoded),
    }
}

async fn title(sidecars: &Sidecars, path: &Path) -> String {
    let mut command = args(&["-v", "error", "-show_entries", "format_tags=title"]);
    command.extend(args(&["-of", "default=noprint_wrappers=1:nokey=1"]));
    command.push(path.into());
    let mut text = String::new();
    let mut collect = |line: &str| text.push_str(line);
    sidecars
        .run(
            Tool::Ffprobe,
            &command,
            &CancellationToken::new(),
            Some(&mut collect),
        )
        .await
        .unwrap();
    text
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mp4_and_mkv_convert_to_every_output() {
    let (dir, sidecars) = setup();
    for (from, audio) in [(Format::Mp4, "aac"), (Format::Mkv, "opus")] {
        let input = clip(&sidecars, dir.path(), from).await;
        for to in OUTPUTS.into_iter().filter(|to| *to != from) {
            let context = format!("{from:?} to {to:?}");
            let output = convert(
                &sidecars,
                &input,
                to,
                OptionValues::default(),
                Settings::default(),
            )
            .await;
            assert_eq!(output.extension().unwrap(), to.extensions()[0], "{context}");
            let info = probe(&sidecars, &output).await;
            let Some(container) = Container::of(to) else {
                assert_eq!(codec(&info, true), Some("gif"), "{context}");
                assert_eq!(info.audio(), None, "{context}");
                continue;
            };
            let video = container
                .video_action("h264")
                .map(|action| expected(action, "h264", |codec| codec.name()));
            assert_eq!(codec(&info, true), video, "{context}");
            let audio = expected(container.audio_action(audio), audio, |codec| codec.name());
            assert_eq!(codec(&info, false), Some(audio), "{context}");
            if let Some(video) = info.video() {
                assert_eq!(
                    (video.width, video.height),
                    (Some(320), Some(240)),
                    "{context}"
                );
            }
            let duration = info.duration.unwrap();
            assert!((duration - 1.0).abs() < 0.2, "{context}: {duration}");
        }
    }
}

async fn video_hash(sidecars: &Sidecars, input: &Path) -> String {
    let hash = input.with_extension("hash");
    let mut command = args(&["-i"]);
    command.push(input.into());
    command.extend(args(&["-map", "0:v", "-c", "copy", "-f", "streamhash"]));
    command.push(hash.clone().into());
    ffmpeg(sidecars, command).await;
    let text = fs::read_to_string(hash).unwrap();
    // Each container has its own time base; the packets themselves must match.
    let packets = text.lines().filter(|line| !line.starts_with("#tb"));
    packets.collect::<Vec<_>>().join("\n")
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn h264_in_mkv_is_copied_into_mp4() {
    let (dir, sidecars) = setup();
    let mkv = clip(&sidecars, dir.path(), Format::Mkv).await;
    let mp4 = convert(
        &sidecars,
        &mkv,
        Format::Mp4,
        OptionValues::default(),
        Settings::default(),
    )
    .await;
    assert_eq!(codec(&probe(&sidecars, &mp4).await, true), Some("h264"));
    assert_eq!(
        video_hash(&sidecars, &mp4).await,
        video_hash(&sidecars, &mkv).await
    );
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn metadata_is_kept_unless_the_setting_is_off() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), Format::Mp4).await;
    let kept = convert(
        &sidecars,
        &input,
        Format::Mkv,
        OptionValues::default(),
        Settings::default(),
    )
    .await;
    assert_eq!(title(&sidecars, &kept).await, TITLE);
    let off = Settings {
        keep_metadata: false,
        ..Settings::default()
    };
    let dropped = convert(&sidecars, &input, Format::Mov, OptionValues::default(), off).await;
    assert_eq!(title(&sidecars, &dropped).await, "");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn gif_options_set_width_frame_rate_and_part() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), Format::Mp4).await;
    let mut options = OptionValues::default();
    options.insert("gifWidth", OptionValue::Number(160.0));
    options.insert("gifFps", OptionValue::Number(5.0));
    options.insert("gifPart", OptionValue::Bool(true));
    options.insert("gifStart", OptionValue::Number(0.2));
    options.insert("gifEnd", OptionValue::Number(0.8));
    let gif = convert(&sidecars, &input, Format::Gif, options, Settings::default()).await;
    let info = probe(&sidecars, &gif).await;
    let video = info.video().unwrap();
    assert_eq!((video.width, video.height), (Some(160), Some(120)));
    let duration = info.duration.unwrap();
    assert!((duration - 0.6).abs() < 0.25, "{duration}");
}
