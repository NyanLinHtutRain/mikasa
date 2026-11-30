//! PDF to PPTX: each page rendered by MuPDF and placed as a full-slide picture.
mod package;
use crate::mupdf;
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::OptionValues;
use std::path::{Path, PathBuf};
use std::sync::Arc;
const ENGINE: &str = "pptx";
const DPI: u32 = 200;
const EMU_PER_INCH: f64 = 914_400.0;
/// PowerPoint's slide size limits: 1 to 56 inches per side.
const MIN_SIDE: f64 = EMU_PER_INCH;
const MAX_SIDE: f64 = 56.0 * EMU_PER_INCH;
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    table.add(ConversionRow {
        inputs: vec![Format::Pdf],
        output: Format::Pptx,
        steps: vec![Step {
            engine: Arc::new(PptxEngine),
            to: Format::Pptx,
        }],
        options: Vec::new(),
        combine: None,
    });
}
struct PptxEngine;
#[async_trait]
impl ConvertEngine for PptxEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        _from: Format,
        to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        if to != Format::Pptx {
            return Err(OpError::Unsupported);
        }
        let folder = tempfile::tempdir()?;
        let pages = mupdf::png_pages(ctx, input, DPI, folder.path()).await?;
        let output = output.to_path_buf();
        let work = tokio::task::spawn_blocking(move || write(&pages, &output));
        work.await.map_err(failed)?
    }
}
fn write(pages: &[PathBuf], output: &Path) -> Result<(), OpError> {
    let sizes = pages
        .iter()
        .map(|page| image::image_dimensions(page).map_err(failed))
        .collect::<Result<Vec<_>, _>>()?;
    let first = *sizes.first().ok_or_else(|| failed("no pages rendered"))?;
    let slide = slide_size(first);
    let slides: Vec<package::Slide> = pages
        .iter()
        .zip(sizes)
        .map(|(image, size)| package::Slide {
            image: image.clone(),
            frame: fit(size, slide),
        })
        .collect();
    package::write(output, slide, &slides)
}
/// The slide size in EMU for a page of `pixels` at [`DPI`], scaled into PowerPoint's limits.
fn slide_size(pixels: (u32, u32)) -> (u64, u64) {
    let per_pixel = EMU_PER_INCH / f64::from(DPI);
    let (width, height) = (
        f64::from(pixels.0) * per_pixel,
        f64::from(pixels.1) * per_pixel,
    );
    let scale = (MAX_SIDE / width.max(height))
        .min(1.0)
        .max(MIN_SIDE / width.min(height));
    let side = |value: f64| (value * scale).round().clamp(MIN_SIDE, MAX_SIDE) as u64;
    (side(width), side(height))
}
/// The largest frame with the aspect of `pixels`, centered on a `slide`: `(x, y, width, height)` in EMU.
fn fit(pixels: (u32, u32), slide: (u64, u64)) -> [u64; 4] {
    let (width, height) = (f64::from(pixels.0), f64::from(pixels.1));
    let scale = (slide.0 as f64 / width).min(slide.1 as f64 / height);
    let frame_width = ((width * scale).round() as u64).min(slide.0);
    let frame_height = ((height * scale).round() as u64).min(slide.1);
    [
        (slide.0 - frame_width) / 2,
        (slide.1 - frame_height) / 2,
        frame_width,
        frame_height,
    ]
}
fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: ENGINE.into(),
        details: details.to_string(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slide_matches_the_page_size_inside_powerpoint_limits() {
        assert_eq!(slide_size((1700, 2200)), (7_772_400, 10_058_400));
        let (width, height) = slide_size((20_000, 10_000));
        assert_eq!(width, MAX_SIDE as u64);
        assert_eq!(height, MAX_SIDE as u64 / 2);
        let (width, height) = slide_size((100, 50));
        assert_eq!((width, height), (MIN_SIDE as u64 * 2, MIN_SIDE as u64));
    }
    #[test]
    fn pages_of_another_shape_are_centered_on_the_slide() {
        assert_eq!(fit((200, 100), (2000, 1000)), [0, 0, 2000, 1000]);
        assert_eq!(fit((100, 100), (2000, 1000)), [500, 0, 1000, 1000]);
        assert_eq!(fit((400, 100), (2000, 1000)), [0, 250, 2000, 500]);
    }
}
