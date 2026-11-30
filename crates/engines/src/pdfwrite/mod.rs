//! Images to PDF with pdf-writer: one page per image, JPEG files embedded without re-encoding.
mod embed;
mod page;
use crate::image::{RASTER, options};
use crate::raw;
use async_trait::async_trait;
use mikasa_core::catalog::{
    CombineEngine, ConversionRow, ConversionTable, ConvertEngine, Format, Step,
};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{Choice, OptionField, OptionKind, OptionValue, OptionValues};
use page::PageSize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
const ENGINE: &str = "pdfwrite";
const PAGE_SIZE: &str = "pageSize";
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let engine = Arc::new(PdfEngine);
    let mut svg = vec![page_size_field()];
    svg.extend(options::svg_width_fields());
    let rows = [
        (RASTER.to_vec(), vec![page_size_field()]),
        (vec![Format::Svg], svg),
        (raw::FORMATS.to_vec(), vec![page_size_field()]),
    ];
    for (inputs, options) in rows {
        table.add(ConversionRow {
            inputs,
            output: Format::Pdf,
            steps: vec![Step {
                engine: engine.clone(),
                to: Format::Pdf,
            }],
            options,
            combine: Some(engine.clone()),
        });
    }
}
fn page_size_field() -> OptionField {
    let choices = [("fit", "Fit to image"), ("a4", "A4"), ("letter", "Letter")]
        .map(|(value, label)| Choice {
            value: value.into(),
            label: label.into(),
        })
        .to_vec();
    options::field(
        PAGE_SIZE,
        "Page size",
        OptionKind::Select { choices },
        Some(OptionValue::Text("fit".into())),
    )
}
struct PdfEngine;
#[async_trait]
impl ConvertEngine for PdfEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        from: Format,
        _to: Format,
        options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        write(ctx, &[(input.to_path_buf(), from)], options, output).await
    }
}
#[async_trait]
impl CombineEngine for PdfEngine {
    async fn combine(
        &self,
        ctx: &JobContext,
        inputs: &[(PathBuf, Format)],
        _to: Format,
        options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        write(ctx, inputs, options, output).await
    }
}
/// Writes one page per input, in order, to `output`.
async fn write(
    ctx: &JobContext,
    inputs: &[(PathBuf, Format)],
    options: &OptionValues,
    output: &Path,
) -> Result<(), OpError> {
    let size = PageSize::from_choice(options.text(PAGE_SIZE));
    let width = options::svg_width(options);
    let mut images = Vec::with_capacity(inputs.len());
    for (index, (input, from)) in inputs.iter().enumerate() {
        let (input, from) = (input.clone(), *from);
        let work = tokio::task::spawn_blocking(move || embed::load(&input, from, width));
        images.push(work.await.map_err(failed)??);
        ctx.progress((index + 1) as f32 / (inputs.len() + 1) as f32, None);
        if ctx.is_cancelled() {
            return Err(OpError::Cancelled);
        }
    }
    let bytes = page::document(&images, size);
    tokio::fs::write(output, bytes).await?;
    Ok(())
}
fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: ENGINE.into(),
        details: details.to_string(),
    }
}
