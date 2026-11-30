//! Raster conversions and image tools with the `image` and `webp` crates; HEIF, RAW and SVG input via sibling modules.
mod codec;
pub(crate) mod exif;
pub(crate) mod options;
pub(crate) mod pixels;
mod preview;
mod tools;
use crate::{raw, svg};
use async_trait::async_trait;
use image::DynamicImage;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::OptionValues;
use options::Encoding;
pub use preview::{ImagePreview, preview};
use std::fs;
use std::path::Path;
use std::sync::Arc;
pub(crate) use tools::{blocking, register as register_tools};
const ENGINE: &str = "image";
pub(crate) const RASTER: [Format; 8] = [
    Format::Jpg,
    Format::Png,
    Format::Webp,
    Format::Heic,
    Format::Tiff,
    Format::Avif,
    Format::Bmp,
    Format::Gif,
];
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let engine: Arc<dyn ConvertEngine> = Arc::new(ImageEngine);
    for output in RASTER {
        let raster = RASTER.into_iter().filter(|input| *input != output);
        let rows = [
            (raster.collect(), options::fields(output)),
            (vec![Format::Svg], options::svg_fields(output)),
            (raw::FORMATS.to_vec(), options::fields(output)),
        ];
        for (inputs, options) in rows {
            table.add(ConversionRow {
                inputs,
                output,
                steps: vec![Step {
                    engine: engine.clone(),
                    to: output,
                }],
                options,
                combine: None,
            });
        }
    }
}
struct ImageEngine;
#[async_trait]
impl ConvertEngine for ImageEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        from: Format,
        to: Format,
        options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let encoding = Encoding::new(options, to, ctx.settings());
        let input = input.to_path_buf();
        let work = tokio::task::spawn_blocking(move || convert(&input, from, to, &encoding));
        let bytes = work.await.map_err(|error| failed(error.to_string()))??;
        // Written here, not in the blocking task, so a cancelled job never writes after cleanup.
        tokio::fs::write(output, bytes).await?;
        Ok(())
    }
}
pub(crate) fn convert(
    input: &Path,
    from: Format,
    to: Format,
    encoding: &Encoding,
) -> Result<Vec<u8>, OpError> {
    let data = fs::read(input)?;
    let image = decode(&data, input, from, encoding.width)?;
    let image = pixels::prepare(image, to, encoding.background);
    let metadata = encoding
        .keep_metadata
        .then(|| exif::read(&data, from))
        .flatten();
    codec::encode(&image, to, encoding.quality, metadata.as_ref())
}
/// Decodes `data` read from `input` upright; `width` sizes SVG input as in [`Encoding`].
pub(crate) fn decode(
    data: &[u8],
    input: &Path,
    from: Format,
    width: Option<u32>,
) -> Result<DynamicImage, OpError> {
    match from {
        Format::Svg => svg::render(data, input.parent(), width),
        _ => codec::decode(data, from),
    }
}
fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: ENGINE.into(),
        details: details.to_string(),
    }
}
