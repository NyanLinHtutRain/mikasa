//! The FFmpeg integration every video and audio feature uses: probe, presets, containers and runs with progress.
mod audio;
pub mod containers;
mod convert;
mod gif;
pub mod presets;
pub mod preview;
pub mod probe;
mod progress;
mod subtitles;
pub mod tags;
mod tools;

pub(crate) use audio::COVER_OUTPUTS;
use mikasa_core::catalog::ConversionTable;
use mikasa_core::errors::OpError;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::ffi::OsString;
use tokio_util::sync::CancellationToken;
pub(crate) use tools::register_tools;

const BASE_ARGS: [&str; 6] = [
    "-hide_banner",
    "-nostdin",
    "-y",
    "-nostats",
    "-progress",
    "pipe:1",
];

/// Adds the video, audio and subtitle conversion rows.
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    convert::add_conversions(table);
    subtitles::add_conversions(table);
}

/// Runs ffmpeg with `args`, reporting the share of `duration` seconds done; cancelling stops it.
pub async fn run(
    sidecars: &Sidecars,
    args: &[OsString],
    duration: Option<f64>,
    cancel: &CancellationToken,
    on_progress: impl FnMut(f32) + Send,
) -> Result<(), OpError> {
    run_at("error", sidecars, args, duration, cancel, on_progress)
        .await
        .map(drop)
}

/// Like `run` at the info log level, returning the end of the log, where filters print what they measured.
pub(crate) async fn run_for_log(
    sidecars: &Sidecars,
    args: &[OsString],
    duration: Option<f64>,
    cancel: &CancellationToken,
    on_progress: impl FnMut(f32) + Send,
) -> Result<String, OpError> {
    run_at("info", sidecars, args, duration, cancel, on_progress).await
}

async fn run_at(
    level: &str,
    sidecars: &Sidecars,
    args: &[OsString],
    duration: Option<f64>,
    cancel: &CancellationToken,
    mut on_progress: impl FnMut(f32) + Send,
) -> Result<String, OpError> {
    let mut full = os_args(&BASE_ARGS);
    full.extend(os_args(&["-loglevel", level]));
    full.extend_from_slice(args);
    let mut on_line = |line: &str| {
        if let Some(fraction) = progress::fraction(line, duration) {
            on_progress(fraction);
        }
    };
    sidecars
        .run_for_log(Tool::Ffmpeg, &full, cancel, Some(&mut on_line))
        .await
}

fn os_args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}
