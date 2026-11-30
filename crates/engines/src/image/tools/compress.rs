use super::resize::scale_to;
use super::{Edited, Source, blocking, encode};
use crate::compress::{self, Goal, Preset, size_label};
use crate::image::RASTER;
use crate::image::options::{has_quality, select};
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionField, OptionValues};
use std::sync::Arc;

const FORMAT: &str = "outputFormat";
const ORIGINAL: &str = "original";
/// Longest side the Small preset keeps.
const SMALL_SIDE: u32 = 1920;
/// Lowest quality the target search tries before it scales the image down.
const MIN_QUALITY: u8 = 40;
const MAX_QUALITY: u8 = 95;
const MIN_SCALE: f64 = 0.05;
const SCALE_STEPS: u32 = 8;
const MAX_ATTEMPTS: u32 = 16;

pub fn fields() -> Vec<OptionField> {
    let mut formats = vec![(ORIGINAL, "Same as original")];
    formats.extend(RASTER.map(|format| (format.id(), format.label())));
    let mut fields = compress::fields();
    fields.push(select(FORMAT, "Output format", &formats, ORIGINAL));
    fields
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
    let (bytes, note) = match compress::goal(options) {
        Goal::Target(target) => search.target(target).await?,
        Goal::Preset(preset) => search.preset(preset).await?,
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
    async fn preset(&mut self, preset: Preset) -> Result<(Vec<u8>, Option<String>), OpError> {
        let (quality, longest) = match preset {
            Preset::Small => (50, Some(SMALL_SIDE)),
            Preset::High => (85, None),
            Preset::Balanced => (70, None),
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
