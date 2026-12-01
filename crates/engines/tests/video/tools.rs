use super::jobs;
use super::media::{args, ffmpeg, probe};
use super::setup;
use mikasa_core::jobs::{Job, JobStatus};
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The test clips run at 10 frames per second with a keyframe every second.
pub(super) const FRAME: f64 = 0.1;
const GOP: f64 = 1.0;
pub(super) const LENGTH: f64 = 6.0;

/// Writes a six-second 320x240 H.264 clip with a tone, as MP4 with AAC or MKV with Opus.
pub(super) async fn clip(sidecars: &Sidecars, dir: &Path, extension: &str) -> PathBuf {
    let (audio, muxer) = match extension {
        "mp4" => ("aac", "mp4"),
        _ => ("libopus", "matroska"),
    };
    let path = dir.join(format!("clip.{extension}"));
    let video = format!("testsrc=duration={LENGTH}:size=320x240:rate=10");
    let tone = format!("sine=duration={LENGTH}");
    let mut command = args(&["-f", "lavfi", "-i", &video, "-f", "lavfi", "-i", &tone]);
    command.extend(args(&[
        "-c:v", "libx264", "-g", "10", "-c:a", audio, "-f", muxer,
    ]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

pub(super) async fn run(
    sidecars: &Sidecars,
    operation: &str,
    input: &Path,
    mut options: OptionValues,
    edit: Value,
) -> Job {
    options.insert("edit", OptionValue::Edit(edit));
    jobs::run(
        sidecars.clone(),
        operation,
        &[input],
        options,
        Settings::default(),
    )
    .await
    .remove(0)
}

/// The files a finished job wrote, by name.
pub(super) fn outputs(job: Job) -> Vec<PathBuf> {
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.unwrap().files
}

pub(super) fn name(path: &Path) -> &str {
    path.file_name().unwrap().to_str().unwrap()
}

pub(super) fn text(pairs: &[(&str, &str)]) -> OptionValues {
    let mut options = OptionValues::default();
    for (key, value) in pairs {
        options.insert(*key, OptionValue::Text((*value).into()));
    }
    options
}

pub(super) async fn duration(sidecars: &Sidecars, path: &Path) -> f64 {
    probe(sidecars, path).await.duration.unwrap()
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn exact_trim_is_within_one_frame() {
    let (dir, sidecars) = setup();
    for extension in ["mp4", "mkv"] {
        let input = clip(&sidecars, dir.path(), extension).await;
        let edit = json!({ "ranges": [{ "start": 1.5, "end": 4.0 }] });
        let job = run(
            &sidecars,
            "video.trim",
            &input,
            text(&[("cut", "exact")]),
            edit,
        )
        .await;
        let [output] = outputs(job).try_into().unwrap();
        assert_eq!(name(&output), format!("clip-trimmed.{extension}"));
        let seconds = duration(&sidecars, &output).await;
        assert!((seconds - 2.5).abs() <= FRAME, "{extension}: {seconds}");
        let video = probe(&sidecars, &output).await.video().unwrap().clone();
        assert_eq!((video.codec.as_str(), video.width), ("h264", Some(320)));
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn fast_trim_is_within_one_keyframe_interval() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "mp4").await;
    let edit = json!({ "ranges": [{ "start": 1.5, "end": 4.0 }] });
    let job = run(
        &sidecars,
        "video.trim",
        &input,
        text(&[("cut", "fast")]),
        edit,
    )
    .await;
    let [output] = outputs(job).try_into().unwrap();
    let seconds = duration(&sidecars, &output).await;
    assert!(
        (2.5 - FRAME..=2.5 + GOP + FRAME).contains(&seconds),
        "{seconds}"
    );
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn trim_without_a_range_explains_what_to_mark() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "mp4").await;
    let job = run(
        &sidecars,
        "video.trim",
        &input,
        OptionValues::default(),
        json!({}),
    )
    .await;
    assert_eq!(job.status, JobStatus::Failed);
    assert_eq!(job.error.unwrap().code, "invalidOptions");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn split_by_points_every_n_seconds_and_equal_parts() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "mp4").await;
    let cases = [
        (
            text(&[("splitBy", "points"), ("cut", "fast")]),
            vec![1.5, 2.7, 1.8],
            GOP,
        ),
        (
            text(&[("splitBy", "every"), ("cut", "exact")]),
            vec![2.0; 3],
            FRAME,
        ),
        (
            text(&[("splitBy", "parts"), ("cut", "exact")]),
            vec![1.5; 4],
            FRAME,
        ),
    ];
    for (mut options, lengths, tolerance) in cases {
        options.insert("partSeconds", OptionValue::Number(2.0));
        options.insert("partCount", OptionValue::Number(4.0));
        let edit = json!({ "points": [4.2, 1.5] });
        let files = outputs(run(&sidecars, "video.split", &input, options, edit).await);
        assert_eq!(files.len(), lengths.len());
        for (index, (file, expected)) in files.iter().zip(lengths).enumerate() {
            assert_eq!(name(file), format!("clip-part{}.mp4", index + 1));
            let seconds = duration(&sidecars, file).await;
            assert!(
                (expected - FRAME..=expected + tolerance + FRAME).contains(&seconds),
                "{}: {seconds}",
                name(file)
            );
        }
        for file in files {
            std::fs::remove_file(file).unwrap();
        }
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn snapshots_save_each_point_or_the_playhead() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "mp4").await;
    let points = json!({ "points": [LENGTH, 0.5] });
    let options = text(&[("imageFormat", "jpg")]);
    let files = outputs(run(&sidecars, "video.snapshot", &input, options, points).await);
    let names: Vec<_> = files.iter().map(|file| name(file)).collect();
    assert_eq!(names, ["clip-snapshot1.jpg", "clip-snapshot2.jpg"]);
    let playhead = json!({ "current": 2.35 });
    let job = run(
        &sidecars,
        "video.snapshot",
        &input,
        OptionValues::default(),
        playhead,
    )
    .await;
    let [png] = outputs(job).try_into().unwrap();
    assert_eq!(name(&png), "clip-snapshot.png");
    for (file, codec) in files
        .iter()
        .map(|file| (file, "mjpeg"))
        .chain([(&png, "png")])
    {
        let still = probe(&sidecars, file).await.video().unwrap().clone();
        assert_eq!(
            (still.codec.as_str(), still.width, still.height),
            (codec, Some(320), Some(240))
        );
    }
}
