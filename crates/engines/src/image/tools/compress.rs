use super::resize::scale_to;
use super::{Edited, Source, blocking, encode};
use crate::image::RASTER;
use crate::image::options::{field, has_quality, select, shown_when};
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues};
use std::sync::Arc;

const MODE: &str = "compressMode";
const PRESET: &str = "preset";
const TARGET: &str = "target";
const TARGET_SIZE: &str = "targetSize";
const FORMAT: &str = "outputFormat";
const ORIGINAL: &str = "original";
const PRESETS: [(&str, &str); 3] = [
    ("small", "Small"),
    ("balanced", "Balanced"),
    ("high", "High quality"),
];
const MEGABYTE: u64 = 1024 * 1024;
/// Longest side the Small preset keeps.
const SMALL_SIDE: u32 = 1920;
/// Lowest quality the target search tries before it scales the image down.
const MIN_QUALITY: u8 = 40;
const MAX_QUALITY: u8 = 95;
const MIN_SCALE: f64 = 0.05;
const SCALE_STEPS: u32 = 8;
const MAX_ATTEMPTS: u32 = 16;

pub fn fields() -> Vec<OptionField> {
    let modes = [(PRESET, "Preset"), (TARGET, "Target size")];
    let mut formats = vec![(ORIGINAL, "Same as original")];
    formats.extend(RASTER.map(|format| (format.id(), format.label())));
    let target = field(
        TARGET_SIZE,
        "Target size",
        OptionKind::FileSize,
        Some(OptionValue::Bytes(MEGABYTE)),
    );
    vec![
        select(MODE, "Mode", &modes, PRESET),
        shown_when(select(PRESET, "Preset", &PRESETS, "balanced"), MODE, PRESET),
        shown_when(target, MODE, TARGET),
        select(FORMAT, "Output format", &formats, ORIGINAL),
    ]
}

pub async fn run(
    ctx: &JobContext,
    source: Source,
    options: &OptionValues,
) -> Result<Edited, OpError> {
    let to = options
        .text(FORMAT)
        .and_then(|id| RASTER.into_iter().find(|format| format.id() == id))
        .unwrap_or(source.format);
    let mut search = Search {
        ctx,
        source: Arc::new(source),
        to,
        attempts: 0,
    };
    let (bytes, note) = match options.text(MODE) {
        Some(TARGET) => {
            let target = options.bytes(TARGET_SIZE).unwrap_or(MEGABYTE);
            search.target(target).await?
        }
        _ => search.preset(options.text(PRESET)).await?,
    };
    Ok(Edited {
        bytes,
        format: to,
        suffix: "compressed",
        note,
    })
}

struct Search<'a> {
    ctx: &'a JobContext,
    source: Arc<Source>,
    to: Format,
    attempts: u32,
}

impl Search<'_> {
    async fn preset(&mut self, preset: Option<&str>) -> Result<(Vec<u8>, Option<String>), OpError> {
        let (quality, longest) = match preset {
            Some("small") => (50, Some(SMALL_SIDE)),
            Some("high") => (85, None),
            _ => (70, None),
        };
        let image = &self.source.image;
        let side = f64::from(image.width().max(image.height()));
        let scale = longest.map_or(1.0, |longest| (f64::from(longest) / side).min(1.0));
        let bytes = self.encode(quality, scale).await?;
        let note = (bytes.len() as u64 >= self.source.size).then(|| {
            format!(
                "{} did not get smaller with this preset. Try Small, a target size or another output format.",
                self.source.name
            )
        });
        Ok((bytes, note))
    }

    /// Searches quality first, then scale, for the largest output that fits in `target` bytes.
    async fn target(&mut self, target: u64) -> Result<(Vec<u8>, Option<String>), OpError> {
        let fits = |bytes: &Vec<u8>| bytes.len() as u64 <= target;
        let full = self.encode(MAX_QUALITY, 1.0).await?;
        if fits(&full) {
            return Ok((full, None));
        }
        if has_quality(self.to) {
            let (mut low, mut high) = (MIN_QUALITY, MAX_QUALITY - 1);
            let mut best = None;
            while low <= high {
                let quality = (low + high) / 2;
                let bytes = self.encode(quality, 1.0).await?;
                if fits(&bytes) {
                    best = Some(bytes);
                    low = quality + 1;
                } else {
                    high = quality - 1;
                }
            }
            if let Some(best) = best {
                return Ok((best, None));
            }
        }
        let (mut low, mut high) = (MIN_SCALE, 1.0);
        let mut best = None;
        for _ in 0..SCALE_STEPS {
            let scale = (low + high) / 2.0;
            let bytes = self.encode(MIN_QUALITY, scale).await?;
            if fits(&bytes) {
                best = Some(bytes);
                low = scale;
            } else {
                high = scale;
            }
        }
        if let Some(best) = best {
            return Ok((best, None));
        }
        let smallest = self.encode(MIN_QUALITY, MIN_SCALE).await?;
        let note = (!fits(&smallest)).then(|| {
            format!(
                "The smallest {} could get is {}, above the {} target. Try a larger target or another output format.",
                self.source.name,
                size_label(smallest.len() as u64),
                size_label(target)
            )
        });
        Ok((smallest, note))
    }

    /// Encodes the source at `quality`, each side scaled by `scale`; lossless outputs ignore quality.
    async fn encode(&mut self, quality: u8, scale: f64) -> Result<Vec<u8>, OpError> {
        self.attempts += 1;
        let fraction = self.attempts.min(MAX_ATTEMPTS) as f32 / (MAX_ATTEMPTS + 1) as f32;
        self.ctx.progress(fraction, None);
        let source = self.source.clone();
        let to = self.to;
        blocking(self.ctx, move || {
            let image = &source.image;
            let side = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
            let scaled = scale_to(image, side(image.width()), side(image.height()));
            encode(scaled, to, quality, source.metadata.as_ref())
        })
        .await
    }
}

/// A size the way the UI's size field shows it, in 1024-byte kilobytes.
fn size_label(bytes: u64) -> String {
    let kilobytes = bytes as f64 / 1024.0;
    if kilobytes < 1024.0 {
        format!("{} KB", kilobytes.ceil())
    } else {
        format!("{:.1} MB", kilobytes / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::size_label;

    #[test]
    fn sizes_read_like_the_size_field() {
        assert_eq!(size_label(51_200), "50 KB");
        assert_eq!(size_label(51_201), "51 KB");
        assert_eq!(size_label(3 * 1024 * 1024 / 2), "1.5 MB");
    }
}
