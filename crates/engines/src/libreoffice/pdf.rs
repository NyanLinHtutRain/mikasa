//! PDF to DOCX through LibreOffice's Writer PDF import, and PDF tables to XLSX.
use super::layout;
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{EngineId, OptionValues};
use std::path::Path;
use std::sync::Arc;

const BEST_EFFORT: &str = "Turning a PDF into an editable file is best effort. Check the text, tables and images against the original PDF.";

pub(super) fn add_conversions(table: &mut ConversionTable) {
    let engine = Arc::new(PdfEngine);
    for output in [Format::Docx, Format::Xlsx] {
        table.add(ConversionRow {
            inputs: vec![Format::Pdf],
            output,
            steps: vec![Step {
                engine: engine.clone(),
                to: output,
            }],
            options: Vec::new(),
            combine: None,
        });
    }
}

struct PdfEngine;

#[async_trait]
impl ConvertEngine for PdfEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        _from: Format,
        to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let (sidecars, cancel) = (ctx.sidecars(), ctx.cancel_token());
        match to {
            Format::Docx => {
                let filter = Some("writer_pdf_import");
                let convert_to = "docx:MS Word 2007 XML";
                super::convert_filtered(sidecars, input, filter, convert_to, output, cancel).await
            }
            Format::Xlsx => to_xlsx(ctx, input, output).await,
            _ => Err(OpError::Unsupported),
        }
    }

    fn requires(&self) -> Option<EngineId> {
        Some(EngineId::LibreOffice)
    }

    fn note(&self, _to: Format) -> Option<&'static str> {
        Some(BEST_EFFORT)
    }
}

/// LibreOffice Calc cannot open PDFs, so the tables come from MuPDF's text layout.
async fn to_xlsx(ctx: &JobContext, input: &Path, output: &Path) -> Result<(), OpError> {
    let work = tempfile::tempdir()?;
    let stext = work.path().join("layout.json");
    crate::mupdf::text_layout(ctx, input, &stext).await?;
    let sheets = layout::sheets(&tokio::fs::read_to_string(&stext).await?).map_err(|error| {
        OpError::EngineFailed {
            engine: "mupdf".into(),
            details: format!("unreadable text layout: {error}"),
        }
    })?;
    let sheet = work.path().join("tables.fods");
    tokio::fs::write(&sheet, layout::flat_ods(&sheets)).await?;
    let convert_to = "xlsx:Calc MS Excel 2007 XML";
    super::convert(
        ctx.sidecars(),
        &sheet,
        convert_to,
        output,
        ctx.cancel_token(),
    )
    .await
}
