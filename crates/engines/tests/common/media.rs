use crate::jobs;
use mikasa_core::catalog::Format;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{JobOutput, OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use mikasa_engines::ffmpeg::probe::{self, MediaInfo};
use mikasa_engines::ffmpeg::tags::{Tags, probe_tags};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

pub fn args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

pub async fn ffmpeg(sidecars: &Sidecars, command: Vec<OsString>) {
    let cancel = CancellationToken::new();
    mikasa_engines::ffmpeg::run(sidecars, &command, None, &cancel, |_| {})
        .await
        .unwrap();
}

/// Runs `convert.<to>` on `input` and returns the one file it wrote.
pub async fn convert(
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

pub async fn probe(sidecars: &Sidecars, path: &Path) -> MediaInfo {
    probe::probe(sidecars, path, &CancellationToken::new())
        .await
        .unwrap()
}

/// The values ffprobe prints for `entries`, such as `stream=sample_rate`, one per line.
pub async fn entries(sidecars: &Sidecars, path: &Path, entries: &str) -> Vec<String> {
    let mut command = args(&["-v", "error", "-show_entries", entries]);
    command.extend(args(&["-of", "default=noprint_wrappers=1:nokey=1"]));
    command.push(path.into());
    let mut lines = Vec::new();
    let mut collect = |line: &str| lines.push(line.to_string());
    sidecars
        .run(
            Tool::Ffprobe,
            &command,
            &CancellationToken::new(),
            Some(&mut collect),
        )
        .await
        .unwrap();
    lines.retain(|line| !line.is_empty());
    lines
}

/// Titles tagged on the file or its streams; Ogg keeps tags on the stream.
pub async fn titles(sidecars: &Sidecars, path: &Path) -> Vec<String> {
    entries(sidecars, path, "format_tags=title:stream_tags=title").await
}

/// The packets of the streams `map` selects, such as `0:v`, without their container's time base.
pub async fn packets(sidecars: &Sidecars, input: &Path, map: &str) -> String {
    let hash = input.with_extension("hash");
    let mut command = args(&["-i"]);
    command.push(input.into());
    command.extend(args(&["-map", map, "-c", "copy", "-f", "streamhash"]));
    command.push(hash.clone().into());
    ffmpeg(sidecars, command).await;
    let text = fs::read_to_string(hash).unwrap();
    let packets = text.lines().filter(|line| !line.starts_with("#tb"));
    packets.collect::<Vec<_>>().join("\n")
}

/// Runs the Metadata tool on `input` and returns what it produced.
pub async fn metadata(
    sidecars: &Sidecars,
    input: &Path,
    options: &[(&str, OptionValue)],
) -> JobOutput {
    let mut values = OptionValues::default();
    for (key, value) in options {
        values.insert(*key, value.clone());
    }
    let job = jobs::run(
        sidecars.clone(),
        "meta.edit",
        &[input],
        values,
        Settings::default(),
    )
    .await
    .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.unwrap()
}

pub async fn read_tags(sidecars: &Sidecars, path: &Path) -> (MediaInfo, Tags) {
    probe_tags(sidecars, path, &CancellationToken::new())
        .await
        .unwrap()
}
