//! Raster conversions with the `image` and `webp` crates.
mod codec;
mod exif;
mod options;
mod pixels;
use ::image::GenericImageView;
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::OptionValues;
use options::Encoding;
use std::fs;
use std::path::Path;
use std::sync::Arc;
const ENGINE: &str = "image";
const RASTER: [Format; 6] = [
    Format::Jpg,
    Format::Png,
    Format::Webp,
    Format::Tiff,
    Format::Bmp,
    Format::Gif,
];
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let engine: Arc<dyn ConvertEngine> = Arc::new(ImageEngine);
    for output in RASTER {
        table.add(ConversionRow {
            inputs: RASTER
                .into_iter()
                .filter(|input| *input != output)
                .collect(),
            output,
            steps: vec![Step {
                engine: engine.clone(),
                to: output,
            }],
            options: options::fields(output),
        });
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
fn convert(
    input: &Path,
    from: Format,
    to: Format,
    encoding: &Encoding,
) -> Result<Vec<u8>, OpError> {
    let data = fs::read(input)?;
    let image = codec::decode(&data, from)?;
    let image = pixels::prepare(image, to, encoding.background);
    let mut bytes = codec::encode(&image, to, encoding.quality)?;
    if encoding.keep_metadata
        && let Some(metadata) = exif::read(&data, from)
    {
        exif::write(&metadata, &mut bytes, to, image.dimensions());
    }
    Ok(bytes)
}
fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: ENGINE.into(),
        details: details.to_string(),
    }
}
