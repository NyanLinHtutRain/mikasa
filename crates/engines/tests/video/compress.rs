use super::jobs;
use super::media::{args, ffmpeg, probe};
use super::setup;
use mikasa_core::jobs::{Job, JobStatus};
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use std::fs;
use std::path::{Path, PathBuf};
/// Writes six seconds of detailed 640x360 video with noisy stereo audio, so every bitrate is used.
async fn busy_clip(sidecars: &Sidecars, dir: &Path) -> PathBuf {
    let path = dir.join("clip.mkv");
    let mut command = args(&["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30:d=6"]);
    command.extend(args(&[
        "-f",
        "lavfi",
        "-i",
        "anoisesrc=d=6:a=0.3",
        "-ac",
        "2",
    ]));
    command.extend(args(&["-c:v", "libx264", "-crf", "12", "-c:a", "flac"]));
    command.extend(args(&["-f", "matroska"]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}
async fn compress(sidecars: &Sidecars, input: &Path, pairs: &[(&str, OptionValue)]) -> Job {
    let mut options = OptionValues::default();
    for (key, value) in pairs {
        options.insert(*key, value.clone());
    }
    jobs::run(
        sidecars.clone(),
        "video.compress",
        &[input],
        options,
        Settings::default(),
    )
    .await
    .remove(0)
}
fn text(value: &str) -> OptionValue {
    OptionValue::Text(value.into())
}
fn target(bytes: u64) -> [(&'static str, OptionValue); 2] {
    [
        ("compressMode", text("target")),
        ("targetSize", OptionValue::Bytes(bytes)),
    ]
}
fn output(job: Job) -> PathBuf {
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let output = job.output.unwrap();
    assert_eq!(output.text, None);
    output.files[0].clone()
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn target_size_lands_within_five_percent_with_either_codec() {
    let (dir, sidecars) = setup();
    let input = busy_clip(&sidecars, dir.path()).await;
    let goal = 400 * 1024;
    for (codec, written) in [("h264", "h264"), ("h265", "hevc")] {
        let options = [target(goal).as_slice(), &[("codec", text(codec))]].concat();
        let path = output(compress(&sidecars, &input, &options).await);
        assert_eq!(path.file_name().unwrap(), "clip-compressed.mkv");
        let size = fs::metadata(&path).unwrap().len();
        let share = size as f64 / goal as f64;
        assert!((0.95..=1.0).contains(&share), "{codec}: {share}");
        let info = probe(&sidecars, &path).await;
        assert_eq!(info.video().unwrap().codec, written);
        assert_eq!(info.audio().unwrap().codec, "aac");
        fs::remove_file(path).unwrap();
    }
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn presets_shrink_and_too_small_targets_fail_clearly() {
    let (dir, sidecars) = setup();
    let input = busy_clip(&sidecars, dir.path()).await;
    let small = [("preset", text("small")), ("resolution", text("480"))];
    let path = output(compress(&sidecars, &input, &small).await);
    assert!(fs::metadata(&path).unwrap().len() < fs::metadata(&input).unwrap().len());
    let video = probe(&sidecars, &path).await.video().unwrap().clone();
    assert_eq!((video.codec.as_str(), video.height), ("h264", Some(360)));
    let job = compress(&sidecars, &input, &target(10 * 1024)).await;
    assert_eq!(job.status, JobStatus::Failed);
    let error = job.error.unwrap();
    assert_eq!(error.code, "invalidOptions");
    assert!(error.message.contains("too small"), "{}", error.message);
}
