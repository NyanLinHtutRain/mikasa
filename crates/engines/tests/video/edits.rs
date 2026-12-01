use super::jobs;
use super::media::{args, ffmpeg, probe};
use super::setup;
use super::tools::{FRAME, LENGTH, clip, duration, name, outputs, run, text};
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use mikasa_engines::ffmpeg::preview::write_frame;
use serde_json::json;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

/// x264 writes its settings into the stream; the test clips use CRF 23 and re-encodes CRF 18.
async fn encoded_at(path: &Path) -> &'static str {
    let bytes = tokio::fs::read(path).await.unwrap();
    let has = |text: &str| {
        bytes
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    };
    match (has("crf=23.0"), has("crf=18.0")) {
        (true, false) => "copied",
        (false, true) => "re-encoded",
        other => panic!("{}: {other:?}", path.display()),
    }
}

async fn job(
    sidecars: &Sidecars,
    operation: &str,
    inputs: &[&Path],
    options: OptionValues,
) -> Vec<PathBuf> {
    let jobs = jobs::run(
        sidecars.clone(),
        operation,
        inputs,
        options,
        Settings::default(),
    )
    .await;
    outputs(jobs.into_iter().next().unwrap())
}

fn order(indexes: &[u32]) -> OptionValues {
    let mut options = OptionValues::default();
    options.insert("order", OptionValue::Order(indexes.to_vec()));
    options
}

/// A two-second 160x120 clip without sound.
async fn silent_clip(sidecars: &Sidecars, dir: &Path) -> PathBuf {
    let path = dir.join("silent.mkv");
    let mut command = args(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=duration=2:size=160x120:rate=10",
    ]);
    command.extend(args(&["-c:v", "libx264", "-f", "matroska"]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

/// `input` copied with a display matrix that shows it turned a quarter.
async fn turned(sidecars: &Sidecars, input: &Path) -> PathBuf {
    let path = input.with_file_name("turned.mp4");
    let mut command = args(&["-display_rotation", "90", "-i"]);
    command.push(input.into());
    command.extend(args(&["-c", "copy", "-f", "mp4"]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

async fn shown_size(sidecars: &Sidecars, path: &Path) -> (u32, u32) {
    probe(sidecars, path)
        .await
        .video()
        .unwrap()
        .display_size()
        .unwrap()
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn matching_videos_join_without_re_encoding_in_the_chosen_order() {
    let (dir, sidecars) = setup();
    let first = clip(&sidecars, dir.path(), "mp4").await;
    let second = dir.path().join("second.mp4");
    std::fs::copy(&first, &second).unwrap();
    let [output] = job(&sidecars, "video.join", &[&first, &second], order(&[1, 0]))
        .await
        .try_into()
        .unwrap();
    assert_eq!(name(&output), "second-joined.mp4");
    assert_eq!(encoded_at(&output).await, "copied");
    let seconds = duration(&sidecars, &output).await;
    assert!((seconds - 2.0 * LENGTH).abs() <= 2.0 * FRAME, "{seconds}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn different_videos_are_fitted_into_the_first_and_re_encoded() {
    let (dir, sidecars) = setup();
    let first = clip(&sidecars, dir.path(), "mp4").await;
    let silent = silent_clip(&sidecars, dir.path()).await;
    let [output] = job(&sidecars, "video.join", &[&first, &silent], order(&[0, 1]))
        .await
        .try_into()
        .unwrap();
    assert_eq!(name(&output), "clip-joined.mp4");
    assert_eq!(encoded_at(&output).await, "re-encoded");
    let info = probe(&sidecars, &output).await;
    assert_eq!(info.audio().unwrap().codec, "aac");
    assert_eq!(info.video().unwrap().display_size(), Some((320, 240)));
    let seconds = info.duration.unwrap();
    assert!((seconds - (LENGTH + 2.0)).abs() <= 2.0 * FRAME, "{seconds}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn speed_changes_video_and_audio_length() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "mp4").await;
    for speed in [4.0, 0.25] {
        let mut options = OptionValues::default();
        options.insert("speed", OptionValue::Number(speed));
        let [output] = job(&sidecars, "video.speed", &[&input], options)
            .await
            .try_into()
            .unwrap();
        assert_eq!(name(&output), "clip-speed.mp4");
        let info = probe(&sidecars, &output).await;
        assert!(info.audio().is_some());
        let seconds = info.duration.unwrap();
        let expected = LENGTH / speed;
        assert!(
            (seconds - expected).abs() <= expected * 0.03 + FRAME,
            "{speed}: {seconds}"
        );
        std::fs::remove_file(output).unwrap();
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn crop_keeps_the_area_drawn_on_the_shown_frame() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "mp4").await;
    let area = json!({ "crop": { "x": 10, "y": 20, "width": 200, "height": 100 } });
    let [output] = outputs(
        run(
            &sidecars,
            "video.crop",
            &input,
            OptionValues::default(),
            area,
        )
        .await,
    )
    .try_into()
    .unwrap();
    assert_eq!(name(&output), "clip-cropped.mp4");
    assert_eq!(shown_size(&sidecars, &output).await, (200, 100));
    let upright = turned(&sidecars, &input).await;
    let frame = dir.path().join("frame.png");
    write_frame(&sidecars, &upright, &frame, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(shown_size(&sidecars, &frame).await, (240, 320));
    let tall = json!({ "crop": { "x": 0, "y": 0, "width": 240, "height": 160 } });
    let [output] = outputs(
        run(
            &sidecars,
            "video.crop",
            &upright,
            OptionValues::default(),
            tall,
        )
        .await,
    )
    .try_into()
    .unwrap();
    assert_eq!(shown_size(&sidecars, &output).await, (240, 160));
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mute_copies_the_video_without_its_audio() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "mkv").await;
    let [output] = job(&sidecars, "video.mute", &[&input], OptionValues::default())
        .await
        .try_into()
        .unwrap();
    assert_eq!(name(&output), "clip-muted.mkv");
    assert_eq!(encoded_at(&output).await, "copied");
    let info = probe(&sidecars, &output).await;
    assert!(info.audio().is_none() && info.video().is_some());
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn rotate_turns_the_picture() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "mp4").await;
    for (turn, size) in [
        ("right", (240, 320)),
        ("left", (240, 320)),
        ("180", (320, 240)),
    ] {
        let [output] = job(
            &sidecars,
            "video.rotate",
            &[&input],
            text(&[("turn", turn)]),
        )
        .await
        .try_into()
        .unwrap();
        assert_eq!(name(&output), "clip-rotated.mp4");
        assert_eq!(shown_size(&sidecars, &output).await, size, "{turn}");
        assert!(probe(&sidecars, &output).await.audio().is_some());
        std::fs::remove_file(output).unwrap();
    }
}
