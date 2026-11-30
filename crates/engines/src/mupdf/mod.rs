//! PDF rendering, text extraction and page tools with the bundled `mutool`.
mod document;
mod merge;
mod organize;
mod password;
mod render;
mod split;

use crate::image::options;
use async_trait::async_trait;
use document::Document;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues, Registry};
use mikasa_core::sidecar::Sidecars;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::NamedTempFile;
use tokio_util::sync::CancellationToken;

const ENGINE: &str = "mupdf";
const DPI: &str = "dpi";
const DEFAULT_DPI: u32 = 300;
const PAGES: &str = "pages";

pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let engine = Arc::new(MupdfEngine);
    let rows = [
        (Format::Jpg, image_fields()),
        (Format::Png, image_fields()),
        (Format::Svg, Vec::new()),
        (Format::Txt, Vec::new()),
    ];
    for (output, options) in rows {
        table.add(ConversionRow {
            inputs: vec![Format::Pdf],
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

pub(crate) fn register_tools(registry: &mut Registry) {
    registry.register(Arc::new(merge::Merge::new()));
    registry.register(Arc::new(split::Split::new()));
    registry.register(Arc::new(organize::Organize::new()));
    registry.register(Arc::new(password::Protect::new()));
    registry.register(Arc::new(password::Unprotect::new()));
}

pub(crate) fn image_fields() -> Vec<OptionField> {
    let dpi = [
        ("72", "72 DPI"),
        ("150", "150 DPI"),
        ("300", "300 DPI"),
        ("600", "600 DPI"),
    ];
    vec![
        options::select(DPI, "Resolution", &dpi, "300"),
        options::field(
            PAGES,
            "Pages",
            OptionKind::PageRanges,
            Some(OptionValue::Text("1-end".into())),
        ),
    ]
}

/// The number of pages in `pdf`; fails with `PasswordRequired` when it is protected.
pub async fn page_count(
    sidecars: &Sidecars,
    pdf: &Path,
    cancel: &CancellationToken,
) -> Result<u32, OpError> {
    Document::new(sidecars, cancel, pdf).page_count().await
}

/// Renders `page` of `pdf` as a PNG that fits in a `size` by `size` pixel box.
pub async fn thumbnail(
    sidecars: &Sidecars,
    pdf: &Path,
    page: u32,
    size: u32,
    output: &Path,
    cancel: &CancellationToken,
) -> Result<(), OpError> {
    let document = Document::new(sidecars, cancel, pdf);
    render::fit_png(&document, page, size, output).await
}

/// Renders every page of `input` into `folder` as PNG at `dpi`, in page order.
pub(crate) async fn png_pages(
    ctx: &JobContext,
    input: &Path,
    dpi: u32,
    folder: &Path,
) -> Result<Vec<PathBuf>, OpError> {
    let mut options = OptionValues::default();
    options.insert(DPI, OptionValue::Text(dpi.to_string()));
    let pages = render::pages(ctx, input, Format::Png, &options, folder).await?;
    Ok(pages.into_iter().map(|(_, path)| path).collect())
}
/// Writes MuPDF's structured text of every page of `input`, with line positions, to `output` as JSON.
pub(crate) async fn text_layout(
    ctx: &JobContext,
    input: &Path,
    output: &Path,
) -> Result<(), OpError> {
    render::text(ctx, input, "stext.json", output).await
}
pub(crate) struct MupdfEngine;

#[async_trait]
impl ConvertEngine for MupdfEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        _from: Format,
        to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        match to {
            Format::Txt => render::text(ctx, input, "txt", output).await,
            _ => Err(OpError::Unsupported),
        }
    }

    fn writes_pages(&self, to: Format) -> bool {
        matches!(to, Format::Jpg | Format::Png | Format::Svg)
    }

    async fn convert_pages(
        &self,
        ctx: &JobContext,
        input: &Path,
        _from: Format,
        to: Format,
        options: &OptionValues,
        folder: &Path,
    ) -> Result<Vec<(u32, PathBuf)>, OpError> {
        render::pages(ctx, input, to, options, folder).await
    }
}

/// Writes the mutool JavaScript `source` to a temporary `.js` file.
fn script(source: &str) -> Result<NamedTempFile, OpError> {
    let mut file = tempfile::Builder::new().suffix(".js").tempfile()?;
    file.write_all(source.as_bytes())?;
    Ok(file)
}
/// The error for a page choice that selects no page of a document of `count` pages.
fn no_pages(count: u32) -> OpError {
    OpError::InvalidOptions(format!(
        "None of the chosen pages are in this PDF. Choose pages from 1 to {count}."
    ))
}
/// `error` with each non-empty secret masked in its details, so passwords never reach logs.
fn redact(error: OpError, secrets: &[&str]) -> OpError {
    match error {
        OpError::EngineFailed {
            engine,
            mut details,
        } => {
            for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
                details = details.replace(secret, "***");
            }
            OpError::EngineFailed { engine, details }
        }
        other => other,
    }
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
    fn redact_masks_secrets_in_engine_details() {
        let error = failed("bad file opened with hunter2 and owner");
        let redacted = redact(error, &["hunter2", "", "owner"]);
        let details = redacted.details().unwrap();
        assert_eq!(details, "mupdf: bad file opened with *** and ***");
    }
}
