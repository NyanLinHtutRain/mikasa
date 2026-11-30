//! PDF compression and PDF/A-2b with the bundled Ghostscript `gs`.
mod compress;
mod pdfwrite;

use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionValues, Registry};
use pdfwrite::Source;
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

/// Adds the sRGB output intent PDF/A requires, from the ICC profile built into `gs`.
const SRGB_OUTPUT_INTENT: &str = "\
[/_objdef {icc} /type /stream /OBJ pdfmark
[{icc} <</N 3>> /PUT pdfmark
[{icc} (%rom%iccprofiles/srgb.icc) (r) file /PUT pdfmark
[/_objdef {intent} /type /dict /OBJ pdfmark
[{intent} <</Type /OutputIntent /S /GTS_PDFA1 /DestOutputProfile {icc} /OutputConditionIdentifier (sRGB)>> /PUT pdfmark
[{Catalog} <</OutputIntents [{intent}]>> /PUT pdfmark";

pub(crate) fn add_conversions(table: &mut ConversionTable) {
    table.add(ConversionRow {
        inputs: vec![Format::Pdf],
        output: Format::PdfA,
        steps: vec![Step {
            engine: Arc::new(GhostscriptEngine),
            to: Format::PdfA,
        }],
        options: Vec::new(),
        combine: None,
    });
}

pub(crate) fn register_tools(registry: &mut Registry) {
    registry.register(Arc::new(compress::Compress::new()));
}

struct GhostscriptEngine;

#[async_trait]
impl ConvertEngine for GhostscriptEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        _from: Format,
        to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        if to != Format::PdfA {
            return Err(OpError::Unsupported);
        }
        // Policy 1 drops features PDF/A forbids instead of quietly writing a plain PDF.
        let args = [
            "-dPDFA=2",
            "-dPDFACompatibilityPolicy=1",
            "-sColorConversionStrategy=RGB",
            "-c",
            SRGB_OUTPUT_INTENT,
        ];
        let args = args.map(OsString::from);
        Source::new(ctx, input).write(&args, output, 0.0..1.0).await
    }
}
