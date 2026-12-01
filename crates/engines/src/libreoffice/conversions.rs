//! Office documents, slides and spreadsheets to PDF, PPT and ODP to PPTX, and slides to images.
use crate::mupdf::{self, MupdfEngine};
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{EngineId, OptionValues};
use std::path::Path;
use std::sync::Arc;
const TO_PDF: [Format; 10] = [
    Format::Docx,
    Format::Odt,
    Format::Pptx,
    Format::Ppt,
    Format::Odp,
    Format::Xlsx,
    Format::Xls,
    Format::Ods,
    Format::Csv,
    Format::Tsv,
];
const TO_PPTX: [Format; 2] = [Format::Ppt, Format::Odp];
const SLIDES: [Format; 3] = [Format::Pptx, Format::Ppt, Format::Odp];
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let engine = Arc::new(LibreOfficeEngine);
    for (inputs, output) in [(&TO_PDF[..], Format::Pdf), (&TO_PPTX[..], Format::Pptx)] {
        table.add(ConversionRow {
            inputs: inputs.to_vec(),
            output,
            steps: vec![Step {
                engine: engine.clone(),
                to: output,
            }],
            options: Vec::new(),
            combine: None,
        });
    }
    let pages = Arc::new(MupdfEngine);
    for output in [Format::Jpg, Format::Png] {
        table.add(ConversionRow {
            inputs: SLIDES.to_vec(),
            output,
            steps: vec![
                Step {
                    engine: engine.clone(),
                    to: Format::Pdf,
                },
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
struct LibreOfficeEngine;
#[async_trait]
impl ConvertEngine for LibreOfficeEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        from: Format,
        to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let convert_to = match to {
            Format::Pdf => "pdf",
            Format::Pptx => "pptx:Impress MS PowerPoint 2007 XML",
            _ => return Err(OpError::Unsupported),
        };
        let infilter = infilter(from);
        let (sidecars, cancel) = (ctx.sidecars(), ctx.cancel_token());
        super::convert_filtered(sidecars, input, infilter, convert_to, output, cancel).await
    }
    fn requires(&self) -> Option<EngineId> {
        Some(EngineId::LibreOffice)
    }
}
/// Text tables open in Calc as UTF-8 with their own delimiter, instead of LibreOffice guessing.
fn infilter(from: Format) -> Option<&'static str> {
    match from {
        Format::Csv => Some("CSV:44,34,UTF8"),
        Format::Tsv => Some("CSV:9,34,UTF8"),
        _ => None,
    }
}
