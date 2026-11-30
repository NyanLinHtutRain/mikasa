use super::jobs;
use super::media::{args, entries, ffmpeg, probe};
use super::setup;
use mikasa_core::jobs::{Job, JobStatus};
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

const LENGTH: f64 = 4.0;
/// volumedetect reports digital silence as about −91 dB.
const SILENT: f64 = -60.0;

/// Writes a four-second stereo clip as `name`, each side a tone or silent.
async fn clip(sidecars: &Sidecars, dir: &Path, name: &str, left: bool, right: bool) -> PathBuf {
    let path = dir.join(name);
    let source = |tone: bool| {
        let filter = if tone {
            "sine="
        } else {
            "anullsrc=channel_layout=mono:"
        };
        format!("{filter}duration={LENGTH}:sample_rate=48000")
    };
    let (left, right) = (source(left), source(right));
    let mut command = args(&["-f", "lavfi", "-i", &left, "-f", "lavfi", "-i", &right]);
    command.extend(args(&["-filter_complex", "[0:a][1:a]amerge=inputs=2"]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

async fn tone(sidecars: &Sidecars, dir: &Path, name: &str) -> PathBuf {
    clip(sidecars, dir, name, true, true).await
}

async fn run(sidecars: &Sidecars, operation: &str, input: &Path, options: OptionValues) -> Job {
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

fn options(pairs: &[(&str, OptionValue)]) -> OptionValues {
    let mut options = OptionValues::default();
    for (key, value) in pairs {
        options.insert(*key, value.clone());
    }
    options
}

fn edit(ranges: Value) -> (&'static str, OptionValue) {
    ("edit", OptionValue::Edit(json!({ "ranges": ranges })))
}

fn text(key: &'static str, value: &str) -> (&'static str, OptionValue) {
    (key, OptionValue::Text(value.into()))
}

fn output(job: Job) -> PathBuf {
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.unwrap().files.remove(0)
}

fn name(path: &Path) -> &str {
    path.file_name().unwrap().to_str().unwrap()
}

/// What ffmpeg logs after reading `input` through `filter`, from `start` for `length` seconds.
async fn analyze(
    sidecars: &Sidecars,
    input: &Path,
    start: f64,
    length: f64,
    filter: &str,
) -> String {
    let mut command = args(&["-hide_banner", "-nostats", "-ss", &start.to_string()]);
    command.extend(args(&["-t", &length.to_string(), "-i"]));
    command.push(input.into());
    command.extend(args(&["-af", filter, "-f", "null", "-"]));
    let cancel = CancellationToken::new();
    sidecars
        .run_for_log(Tool::Ffmpeg, &command, &cancel, None)
        .await
        .unwrap()
}

/// The number after `key` in the last line of `log` that has it.
fn value(log: &str, key: &str) -> f64 {
    let line = log.lines().rev().find(|line| line.contains(key)).unwrap();
    let rest = &line[line.find(key).unwrap() + key.len()..];
    rest.split_whitespace().next().unwrap().parse().unwrap()
}

/// The peak level in dBFS from `start` for `length` seconds, of the left, right or all channels.
async fn peak(sidecars: &Sidecars, input: &Path, start: f64, length: f64, channel: &str) -> f64 {
    let filter = match channel {
        "left" => "pan=mono|c0=c0,volumedetect",
        "right" => "pan=mono|c0=c1,volumedetect",
        _ => "volumedetect",
    };
    let log = analyze(sidecars, input, start, length, filter).await;
    value(&log, "max_volume:")
}

async fn duration(sidecars: &Sidecars, path: &Path) -> f64 {
    probe(sidecars, path).await.duration.unwrap()
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn normalized_loudness_is_within_1_lu_of_the_target() {
    let (dir, sidecars) = setup();
    for extension in ["wav", "mp3", "opus"] {
        let input = tone(&sidecars, dir.path(), &format!("tone.{extension}")).await;
        for (target, lufs) in [("podcast", -16.0), ("music", -14.0), ("broadcast", -23.0)] {
            let job = run(
                &sidecars,
                "audio.normalize",
                &input,
                options(&[text("target", target)]),
            )
            .await;
            let output = output(job);
            assert!(name(&output).starts_with("tone-normalized"), "{output:?}");
            assert_eq!(output.extension().unwrap(), extension);
            let log = analyze(&sidecars, &output, 0.0, LENGTH, "ebur128").await;
            let loudness = value(&log, "I:");
            assert!(
                (loudness - lufs).abs() <= 1.0,
                "{output:?} {target}: {loudness}"
            );
            let source = probe(&sidecars, &input).await;
            let normalized = probe(&sidecars, &output).await;
            let rate =
                |info: &mikasa_engines::ffmpeg::probe::MediaInfo| info.audio().unwrap().sample_rate;
            assert_eq!(rate(&normalized), rate(&source), "{output:?}");
        }
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn normalizing_silence_explains_why_it_cannot() {
    let (dir, sidecars) = setup();
    let input = clip(&sidecars, dir.path(), "quiet.wav", false, false).await;
    let job = run(&sidecars, "audio.normalize", &input, options(&[])).await;
    assert_eq!(job.status, JobStatus::Failed);
    assert_eq!(job.error.unwrap().code, "invalidOptions");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn bleep_replaces_only_the_marked_ranges() {
    let (dir, sidecars) = setup();
    let ranges = json!([{ "start": 1.0, "end": 2.0 }, { "start": 2.5, "end": 3.0 }]);
    let speech = tone(&sidecars, dir.path(), "speech.wav").await;
    let silenced = run(
        &sidecars,
        "audio.bleep",
        &speech,
        options(&[edit(ranges.clone()), text("bleepWith", "silence")]),
    )
    .await;
    let silenced = output(silenced);
    assert_eq!(name(&silenced), "speech-bleeped.wav");
    assert!(peak(&sidecars, &silenced, 1.1, 0.8, "all").await < SILENT);
    assert!(peak(&sidecars, &silenced, 2.6, 0.3, "all").await < SILENT);
    assert!(peak(&sidecars, &silenced, 0.1, 0.8, "all").await > -30.0);
    assert!(peak(&sidecars, &silenced, 2.1, 0.3, "all").await > -30.0);
    let quiet = clip(&sidecars, dir.path(), "quiet.wav", false, false).await;
    let beeped = output(run(&sidecars, "audio.bleep", &quiet, options(&[edit(ranges)])).await);
    assert!(peak(&sidecars, &beeped, 1.1, 0.8, "all").await > -12.0);
    assert!(peak(&sidecars, &beeped, 2.6, 0.3, "all").await > -12.0);
    assert!(peak(&sidecars, &beeped, 0.1, 0.8, "all").await < SILENT);
    assert!(peak(&sidecars, &beeped, 3.2, 0.7, "all").await < SILENT);
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn channels_change_to_mono_stereo_or_swap() {
    let (dir, sidecars) = setup();
    let left = clip(&sidecars, dir.path(), "left.flac", true, false).await;
    let count = async |path: &Path| entries(&sidecars, path, "stream=channels").await;
    let mono = run(
        &sidecars,
        "audio.channels",
        &left,
        options(&[text("channels", "mono")]),
    )
    .await;
    let mono = output(mono);
    assert_eq!(name(&mono), "left-mono.flac");
    assert_eq!(count(&mono).await, ["1"]);
    let stereo = run(
        &sidecars,
        "audio.channels",
        &mono,
        options(&[text("channels", "stereo")]),
    )
    .await;
    let stereo = output(stereo);
    assert_eq!(count(&stereo).await, ["2"]);
    assert!(peak(&sidecars, &stereo, 0.0, LENGTH, "right").await > -30.0);
    let swapped = run(
        &sidecars,
        "audio.channels",
        &left,
        options(&[text("channels", "swap")]),
    )
    .await;
    let swapped = output(swapped);
    assert_eq!(count(&swapped).await, ["2"]);
    assert!(peak(&sidecars, &swapped, 0.0, LENGTH, "left").await < SILENT);
    assert!(peak(&sidecars, &swapped, 0.0, LENGTH, "right").await > -30.0);
    let job = run(
        &sidecars,
        "audio.channels",
        &mono,
        options(&[text("channels", "swap")]),
    )
    .await;
    assert_eq!(job.status, JobStatus::Failed);
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn trim_keeps_the_range_and_fades_it() {
    let (dir, sidecars) = setup();
    let input = tone(&sidecars, dir.path(), "song.ogg").await;
    let fade = ("fadeIn", OptionValue::Number(0.5));
    let range = json!([{ "start": 1.0, "end": 3.0 }]);
    let job = run(
        &sidecars,
        "audio.trim",
        &input,
        options(&[edit(range), fade]),
    )
    .await;
    let output = output(job);
    assert_eq!(name(&output), "song-trimmed.ogg");
    let seconds = duration(&sidecars, &output).await;
    assert!((seconds - 2.0).abs() < 0.05, "{seconds}");
    let start = peak(&sidecars, &output, 0.0, 0.05, "all").await;
    let middle = peak(&sidecars, &output, 1.0, 0.5, "all").await;
    assert!(start < middle - 10.0, "{start} {middle}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn speed_changes_the_duration() {
    let (dir, sidecars) = setup();
    let input = tone(&sidecars, dir.path(), "talk.m4a").await;
    for (speed, expected) in [(2.0, LENGTH / 2.0), (0.5, LENGTH * 2.0)] {
        let speed = ("speed", OptionValue::Number(speed));
        let output = output(run(&sidecars, "audio.speed", &input, options(&[speed])).await);
        assert!(name(&output).starts_with("talk-speed"), "{output:?}");
        let seconds = duration(&sidecars, &output).await;
        assert!((seconds - expected).abs() < 0.1, "{seconds}");
    }
}
