mod common;

use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::sidecar::{Sidecars, Tool};
use mikasa_engines::ffmpeg::containers::Container;
use mikasa_engines::ffmpeg::presets::{Quality, Resolution};
use mikasa_engines::ffmpeg::{self, probe};
use std::ffi::OsString;
use std::path::Path;
use tokio_util::sync::CancellationToken;

const OUTPUTS: [Format; 14] = [
    Format::Mp4,
    Format::Mov,
    Format::Mkv,
    Format::Webm,
    Format::Avi,
    Format::Wmv,
    Format::Mp3,
    Format::M4a,
    Format::Wav,
    Format::Flac,
    Format::Ogg,
    Format::Opus,
    Format::Aiff,
    Format::Wma,
];

fn args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// Writes a one-second 320x240 H.264 and AAC clip to `output`, returning the progress reported.
async fn generate_clip(sidecars: &Sidecars, output: &Path) -> Vec<f32> {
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
        "aac",
        "-f",
        "mp4",
    ]);
    command.push(output.into());
    let mut reported = Vec::new();
    ffmpeg::run(
        sidecars,
        &command,
        Some(1.0),
        &CancellationToken::new(),
        |fraction| reported.push(fraction),
    )
    .await
    .unwrap();
    reported
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn probe_reads_streams_and_duration_of_generated_media() {
    let (dir, sidecars) = common::sidecars(&[Tool::Ffmpeg, Tool::Ffprobe]);
    let clip = dir.path().join("clip.tmp");
    let reported = generate_clip(&sidecars, &clip).await;
    assert_eq!(reported.last(), Some(&1.0));
    assert!(reported.is_sorted());

    let info = probe::probe(&sidecars, &clip, &CancellationToken::new())
        .await
        .unwrap();
    let duration = info.duration.unwrap();
    assert!((duration - 1.0).abs() < 0.1, "{duration}");
    let video = info.video().unwrap();
    assert_eq!(
        (video.codec.as_str(), video.width, video.height),
        ("h264", Some(320), Some(240))
    );
    assert_eq!(info.audio().unwrap().codec, "aac");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn every_container_encodes_its_default_codecs_at_each_resolution_filter() {
    let (dir, sidecars) = common::sidecars(&[Tool::Ffmpeg, Tool::Ffprobe]);
    let clip = dir.path().join("clip.mp4");
    generate_clip(&sidecars, &clip).await;
    let cancel = CancellationToken::new();
    for format in OUTPUTS {
        let container = Container::of(format).unwrap();
        let output = dir.path().join(format!("{}.tmp", format.extensions()[0]));
        let mut command = args(&["-i"]);
        command.push(clip.clone().into());
        match container.video {
            Some(video) => {
                command.extend(args(&["-vf", &Resolution::P480.filter()]));
                command.extend(video.args(Quality::Balanced));
            }
            None => command.extend(args(&["-vn"])),
        }
        let audio = container.audio;
        command.extend(audio.args(audio.preset_kbps(Quality::Balanced)));
        command.extend(args(&["-f", container.muxer]));
        command.push(output.clone().into());
        ffmpeg::run(&sidecars, &command, None, &cancel, |_| {})
            .await
            .unwrap_or_else(|error| panic!("{format:?}: {:?}", error.details()));

        let info = probe::probe(&sidecars, &output, &cancel).await.unwrap();
        assert_eq!(info.audio().unwrap().codec, audio.name(), "{format:?}");
        let video = info.video();
        assert_eq!(
            video.map(|stream| stream.codec.as_str()),
            container.video.map(|codec| codec.name()),
            "{format:?}"
        );
        if let Some(video) = video {
            assert_eq!((video.width, video.height), (Some(320), Some(240)));
        }
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn cancelled_runs_stop_with_cancelled() {
    let (dir, sidecars) = common::sidecars(&[Tool::Ffmpeg]);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let mut command = args(&["-f", "lavfi", "-i", "testsrc=duration=60", "-f", "mp4"]);
    command.push(dir.path().join("long.tmp").into());
    let result = ffmpeg::run(&sidecars, &command, Some(60.0), &cancel, |_| {}).await;
    assert!(matches!(result, Err(OpError::Cancelled)));
}
