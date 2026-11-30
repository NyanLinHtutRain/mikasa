//! The FFmpeg integration every video and audio feature uses: probe, presets, containers and runs with progress.
mod audio;
pub mod containers;
mod convert;
mod gif;
pub mod presets;
pub mod preview;
pub mod probe;
mod progress;
mod tools;

pub(crate) use convert::add_conversions;
use mikasa_core::errors::OpError;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::ffi::OsString;
use tokio_util::sync::CancellationToken;
pub(crate) use tools::register_tools;

const BASE_ARGS: [&str; 8] = [
    "-hide_banner",
    "-nostdin",
    "-y",
    "-loglevel",
    "error",
    "-nostats",
    "-progress",
    "pipe:1",
];

/// Runs ffmpeg with `args`, reporting the share of `duration` seconds done; cancelling stops it.
pub async fn run(
    sidecars: &Sidecars,
    args: &[OsString],
    duration: Option<f64>,
    cancel: &CancellationToken,
    mut on_progress: impl FnMut(f32) + Send,
) -> Result<(), OpError> {
    let mut full: Vec<OsString> = BASE_ARGS.iter().map(OsString::from).collect();
    full.extend_from_slice(args);
    let mut on_line = |line: &str| {
        if let Some(fraction) = progress::fraction(line, duration) {
            on_progress(fraction);
        }
    };
    sidecars
        .run(Tool::Ffmpeg, &full, cancel, Some(&mut on_line))
        .await
}

fn os_args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}
