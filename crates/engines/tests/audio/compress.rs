use super::jobs;
use super::media::{args, ffmpeg, probe};
use super::setup;
use mikasa_core::jobs::{Job, JobStatus};
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use std::fs;
use std::path::{Path, PathBuf};
/// Writes eight seconds of a tone mixed with noise, so encoders use every bit they are given.
async fn busy(sidecars: &Sidecars, dir: &Path, name: &str, codec: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let mut command = args(&["-f", "lavfi", "-i", "sine=d=8", "-f", "lavfi"]);
    command.extend(args(&["-i", "anoisesrc=d=8:a=0.2", "-filter_complex"]));
    command.extend(args(&["[0][1]amerge=inputs=2", "-ar", "44100"]));
    command.extend(args(codec));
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
        "audio.compress",
        &[input],
        options,
        Settings::default(),
    )
    .await
    .remove(0)
}
fn target(bytes: u64) -> [(&'static str, OptionValue); 2] {
    [
        ("compressMode", OptionValue::Text("target".into())),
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
async fn target_size_lands_within_five_percent() {
    let (dir, sidecars) = setup();
    let inputs = [
        (
            "song.wav",
            &["-c:a", "pcm_s16le", "-f", "wav"][..],
            "song-compressed.mp3",
        ),
        (
            "song.m4a",
            &["-c:a", "aac", "-b:a", "256k", "-f", "ipod"],
            "song-compressed.m4a",
        ),
        (
            "song.ogg",
            &["-c:a", "libvorbis", "-b:a", "192k", "-f", "ogg"],
            "song-compressed.ogg",
        ),
        (
            "song.opus",
            &[
                "-c:a", "libopus", "-b:a", "256k", "-ar", "48000", "-f", "opus",
            ],
            "song-compressed.opus",
        ),
    ];
    for (name, codec, written) in inputs {
        let input = busy(&sidecars, dir.path(), name, codec).await;
        for goal in [60 * 1024, 120 * 1024] {
            let path = output(compress(&sidecars, &input, &target(goal)).await);
            assert_eq!(path.file_name().unwrap(), written);
            let share = fs::metadata(&path).unwrap().len() as f64 / goal as f64;
            assert!((0.95..=1.0).contains(&share), "{name} at {goal}: {share}");
            fs::remove_file(path).unwrap();
        }
    }
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn presets_lower_the_bitrate_and_too_small_targets_fail_clearly() {
    let (dir, sidecars) = setup();
    let input = busy(
        &sidecars,
        dir.path(),
        "song.flac",
        &["-c:a", "flac", "-f", "flac"],
    )
    .await;
    let small = [("preset", OptionValue::Text("small".into()))];
    let path = output(compress(&sidecars, &input, &small).await);
    assert_eq!(path.file_name().unwrap(), "song-compressed.mp3");
    assert!(fs::metadata(&path).unwrap().len() < fs::metadata(&input).unwrap().len());
    assert_eq!(probe(&sidecars, &path).await.audio().unwrap().codec, "mp3");
    let job = compress(&sidecars, &input, &target(10 * 1024)).await;
    assert_eq!(job.status, JobStatus::Failed);
    let error = job.error.unwrap();
    assert_eq!(error.code, "invalidOptions");
    assert!(error.message.contains("too small"), "{}", error.message);
}
