//! Video and audio Compress (COMP-VID, COMP-AUD): presets, or average bitrates computed for a target size.
mod audio;
mod video;
use crate::compress::{self, Preset, size_label};
use crate::ffmpeg::presets::Quality;
use mikasa_core::errors::OpError;
use mikasa_core::operations::Registry;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;
/// Share of the target the bitrate aims at, leaving room for container overhead.
const AIM: f64 = 0.97;
/// Smallest share of the target an attempt may reach before another is tried.
const LOWEST: f64 = 0.95;
pub(super) fn register(registry: &mut Registry) {
    registry.register(Arc::new(video::VideoCompress::new()));
    registry.register(Arc::new(audio::AudioCompress::new()));
}
fn quality(preset: Preset) -> Quality {
    match preset {
        Preset::Small => Quality::Small,
        Preset::Balanced => Quality::Balanced,
        Preset::High => Quality::High,
    }
}
/// The average bitrate in kbps that fills [`AIM`] of `target` bytes over `duration` seconds.
fn budget_kbps(target: u64, duration: f64) -> f64 {
    target as f64 * AIM * 8.0 / duration / 1000.0
}
/// The kbps an attempt of `size` bytes went over (or, when negative, under) the aimed size.
fn excess_kbps(size: u64, target: u64, duration: f64) -> f64 {
    (size as f64 - target as f64 * AIM) * 8.0 / duration / 1000.0
}
/// The kbps that would have made an attempt at `kbps` of `size` bytes fill the aimed size.
fn scaled_kbps(kbps: u32, size: u64, target: u64) -> f64 {
    f64::from(kbps) * target as f64 * AIM / size as f64
}
fn too_small(name: &str, target: u64, duration: f64, min_kbps: u32) -> OpError {
    let needed = (f64::from(min_kbps) * 1000.0 * duration / 8.0 / AIM).ceil() as u64;
    OpError::InvalidOptions(format!(
        "A {} target is too small for {name}. It needs at least {}; try a larger target.",
        size_label(target),
        size_label(needed)
    ))
}
/// Encoded attempts at a target size, keeping the largest that fits or else the smallest.
struct Attempts {
    folder: TempDir,
    target: u64,
    count: usize,
    best: Option<(u64, PathBuf)>,
}
impl Attempts {
    fn new(target: u64) -> Result<Self, OpError> {
        Ok(Self {
            folder: tempfile::tempdir()?,
            target,
            count: 0,
            best: None,
        })
    }
    fn folder(&self) -> &Path {
        self.folder.path()
    }
    fn next_path(&mut self) -> PathBuf {
        self.count += 1;
        self.folder.path().join(format!("attempt{}", self.count))
    }
    /// Records the attempt written to `path`; true when it is close enough under the target.
    async fn record(&mut self, path: PathBuf) -> Result<(u64, bool), OpError> {
        let size = tokio::fs::metadata(&path).await?.len();
        let fits = |size: u64| size <= self.target;
        let better = match &self.best {
            None => true,
            Some((best, _)) if fits(*best) => fits(size) && size > *best,
            Some((best, _)) => fits(size) || size < *best,
        };
        if better {
            self.best = Some((size, path));
        }
        let close = fits(size) && size as f64 >= self.target as f64 * LOWEST;
        Ok((size, close))
    }
    /// Copies the best attempt to `output` and returns the note to show when it is above the target.
    async fn finish(self, name: &str, output: &Path) -> Result<Option<String>, OpError> {
        let (size, path) = self.best.ok_or(OpError::Unsupported)?;
        tokio::fs::copy(&path, output).await?;
        Ok((size > self.target).then(|| compress::above_target(name, size, self.target)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_budget_fills_the_aimed_share_of_the_target() {
        let budget = budget_kbps(1_000_000, 8.0);
        assert!((budget - 970.0).abs() < 1e-9);
        assert!(excess_kbps(1_000_000, 1_000_000, 8.0) > 29.9);
        assert!(excess_kbps(900_000, 1_000_000, 8.0) < 0.0);
        assert!((scaled_kbps(100, 1_940_000, 1_000_000) - 50.0).abs() < 1e-9);
    }
    #[test]
    fn too_small_targets_name_the_size_needed() {
        let message = too_small("song.mp3", 10 * 1024, 60.0, 32).to_string();
        assert_eq!(
            message,
            "A 10 KB target is too small for song.mp3. It needs at least 242 KB; try a larger target."
        );
    }
    async fn attempt(attempts: &mut Attempts, size: usize) -> (u64, bool) {
        let path = attempts.next_path();
        tokio::fs::write(&path, vec![0; size]).await.unwrap();
        attempts.record(path).await.unwrap()
    }
    #[tokio::test]
    async fn keeps_the_largest_attempt_that_fits_or_else_the_smallest() {
        let mut attempts = Attempts::new(1000).unwrap();
        assert_eq!(attempt(&mut attempts, 1200).await, (1200, false));
        assert_eq!(attempt(&mut attempts, 1100).await, (1100, false));
        assert_eq!(attempts.best.as_ref().unwrap().0, 1100);
        assert_eq!(attempt(&mut attempts, 900).await, (900, false));
        assert_eq!(attempt(&mut attempts, 1050).await, (1050, false));
        assert_eq!(attempt(&mut attempts, 960).await, (960, true));
        assert_eq!(attempts.best.as_ref().unwrap().0, 960);
        let folder = tempfile::tempdir().unwrap();
        let output = folder.path().join("output");
        let note = attempts.finish("a.mp3", &output).await.unwrap();
        assert_eq!(note, None);
        assert_eq!(std::fs::metadata(output).unwrap().len(), 960);
    }
}
