//! Pages and Keynote input from the preview PDF embedded in the file, and Pages output on macOS.
mod export;
use crate::mupdf::{self, MupdfEngine};
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::OptionValues;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use zip::ZipArchive;

const ENGINE: &str = "iwork";
const PREVIEW: &str = "QuickLook/Preview.pdf";
pub use export::pages_installed;
/// Pages output reuses the DOCX rows, so it is added after every engine that writes DOCX.
pub(crate) fn add_exports(table: &mut ConversionTable) {
    export::add_conversions(table);
}

pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let preview = Arc::new(PreviewEngine);
    let to_pdf = || Step {
        engine: preview.clone(),
        to: Format::Pdf,
    };
    table.add(ConversionRow {
        inputs: vec![Format::Pages, Format::Keynote],
        output: Format::Pdf,
        steps: vec![to_pdf()],
        options: Vec::new(),
        combine: None,
    });
    let pages = Arc::new(MupdfEngine);
    for output in [Format::Jpg, Format::Png] {
        table.add(ConversionRow {
            inputs: vec![Format::Keynote],
            output,
            steps: vec![
                to_pdf(),
                Step {
                    engine: pages.clone(),
                    to: output,
                },
            ],
            options: mupdf::image_fields(),
            combine: None,
        });
    }
}

struct PreviewEngine;

#[async_trait]
impl ConvertEngine for PreviewEngine {
    async fn convert(
        &self,
        _ctx: &JobContext,
        input: &Path,
        from: Format,
        _to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let (input, output) = (input.to_path_buf(), output.to_path_buf());
        let work = tokio::task::spawn_blocking(move || extract(&input, from, &output));
        work.await.map_err(failed)?
    }
}

/// Copies the preview PDF out of the `from` file at `input` to `output`.
fn extract(input: &Path, from: Format, output: &Path) -> Result<(), OpError> {
    let mut archive = ZipArchive::new(File::open(input)?).map_err(failed)?;
    let name = archive
        .file_names()
        .filter_map(Result::ok)
        .find(|name| name.eq_ignore_ascii_case(PREVIEW))
        .map(|name| name.into_owned())
        .ok_or_else(|| no_preview(from))?;
    let mut preview = archive.by_name(&name).map_err(failed)?;
    std::io::copy(&mut preview, &mut File::create(output)?)?;
    Ok(())
}

fn no_preview(from: Format) -> OpError {
    let app = from.label();
    OpError::InvalidOptions(format!(
        "This {app} file has no preview inside it. Open it in {app}, choose File > Export To > PDF, then convert that PDF."
    ))
}

fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: ENGINE.into(),
        details: details.to_string(),
    }
}
