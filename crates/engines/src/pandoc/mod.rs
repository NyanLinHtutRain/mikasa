//! Document conversions and the RTF clipboard fallback with the bundled `pandoc`.
mod clean_docx;
mod docx_borders;
mod rtfd;
mod text;

pub use clean_docx::CleanDocx;

use crate::image::options;
use crate::mupdf::MupdfEngine;
use crate::script;
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionField, OptionValues};
use mikasa_core::sidecar::{Sidecars, Tool};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const ENGINE: &str = "pandoc";
const FLAVOR: &str = "flavor";
const COMMONMARK: &str = "commonmark";
const GITHUB: &str = "gfm";
pub(crate) const MEDIA_FILTER: &str = include_str!("media.lua");
const PDF_FILTER: &str = include_str!("pdf.lua");
const INPUTS: [Format; 8] = [
    Format::Docx,
    Format::Odt,
    Format::Rtf,
    Format::Rtfd,
    Format::Markdown,
    Format::Txt,
    Format::Html,
    Format::Epub,
];
const OUTPUTS: [Format; 6] = [
    Format::Docx,
    Format::Odt,
    Format::Markdown,
    Format::Txt,
    Format::Html,
    Format::Epub,
];

pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let engine = Arc::new(PandocEngine { from_pdf: false });
    for output in OUTPUTS {
        table.add(ConversionRow {
            inputs: INPUTS
                .into_iter()
                .filter(|input| accepts(*input, output))
                .collect(),
            output,
            steps: vec![Step {
                engine: engine.clone(),
                to: output,
            }],
            options: fields(output),
            combine: None,
        });
    }
    let (html, reflow) = (
        Arc::new(MupdfEngine),
        Arc::new(PandocEngine { from_pdf: true }),
    );
    for output in [Format::Markdown, Format::Epub] {
        table.add(ConversionRow {
            inputs: vec![Format::Pdf],
            output,
            steps: vec![
                Step {
                    engine: html.clone(),
                    to: Format::Html,
                },
                Step {
                    engine: reflow.clone(),
                    to: output,
                },
            ],
            options: fields(output),
            combine: None,
        });
    }
}

fn fields(output: Format) -> Vec<OptionField> {
    if output == Format::Markdown {
        vec![flavor_field()]
    } else {
        Vec::new()
    }
}

/// RTFD is a macOS format, so it is read only there (FEATURES.md CONV-DOC).
fn accepts(input: Format, output: Format) -> bool {
    input != output && (input != Format::Rtfd || cfg!(target_os = "macos"))
}

fn flavor_field() -> OptionField {
    let flavors = [(GITHUB, "GitHub"), (COMMONMARK, "CommonMark")];
    options::select(FLAVOR, "Flavor", &flavors, GITHUB)
}

struct PandocEngine {
    /// The input is MuPDF's HTML of a PDF, whose headings and lists need fixing.
    from_pdf: bool,
}

#[async_trait]
impl ConvertEngine for PandocEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        from: Format,
        to: Format,
        options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let reader = reader(from).ok_or(OpError::Unsupported)?;
        let writer = writer(to, options).ok_or(OpError::Unsupported)?;
        let staging = tempfile::tempdir()?;
        let (original, folder) = (input.to_path_buf(), staging.path().to_path_buf());
        let work = tokio::task::spawn_blocking(move || stage(&original, from, &folder));
        let source = work.await.map_err(failed)??;
        let pdf_filter = self.from_pdf.then(|| script::write(PDF_FILTER, ".lua"));
        let pdf_filter = pdf_filter.transpose()?;
        let filter = script::write(MEDIA_FILTER, ".lua")?;
        let mut args: Vec<OsString> = vec![
            "--sandbox".into(),
            format!("--from={reader}").into(),
            format!("--to={writer}").into(),
        ];
        for filter in pdf_filter.iter().chain([&filter]) {
            args.extend(["--lua-filter".into(), filter.path().into()]);
        }
        args.extend(["--output".into(), output.into()]);
        if to == Format::Html {
            args.extend(["--standalone".into(), "--embed-resources".into()]);
        }
        args.extend(["--".into(), source.into()]);
        ctx.sidecars()
            .run(Tool::Pandoc, &args, ctx.cancel_token(), None)
            .await
    }
}

/// The file pandoc reads for `input`: RTFD and TXT are rewritten into `folder` first.
fn stage(input: &Path, from: Format, folder: &Path) -> Result<PathBuf, OpError> {
    match from {
        Format::Rtfd => rtfd::to_rtf(input, folder),
        Format::Txt => text::to_html(input, folder),
        _ => Ok(input.to_path_buf()),
    }
}

fn reader(from: Format) -> Option<&'static str> {
    Some(match from {
        Format::Docx => "docx",
        Format::Odt => "odt",
        Format::Rtf | Format::Rtfd => "rtf",
        Format::Markdown => GITHUB,
        Format::Txt | Format::Html => "html",
        Format::Epub => "epub",
        _ => return None,
    })
}

fn writer(to: Format, options: &OptionValues) -> Option<&'static str> {
    Some(match to {
        Format::Docx => "docx",
        Format::Odt => "odt",
        Format::Markdown if options.text(FLAVOR) == Some(COMMONMARK) => COMMONMARK,
        Format::Markdown => GITHUB,
        Format::Txt => "plain",
        Format::Html => "html",
        Format::Epub => "epub",
        _ => return None,
    })
}

/// Names a staged copy of `input` after it, so pandoc's default document title stays the same.
fn staged_name(input: &Path, folder: &Path, extension: &str) -> PathBuf {
    let mut name = input
        .file_stem()
        .unwrap_or("document".as_ref())
        .to_os_string();
    name.push(format!(".{extension}"));
    folder.join(name)
}

fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: ENGINE.into(),
        details: details.to_string(),
    }
}

/// Converts RTF text to HTML, for clipboard content that has no HTML version.
pub async fn rtf_to_html(
    sidecars: &Sidecars,
    rtf: &str,
    cancel: &CancellationToken,
) -> Result<String, OpError> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("clipboard.rtf");
    let output = dir.path().join("clipboard.html");
    fs::write(&input, rtf)?;
    let args: Vec<OsString> = vec![
        "--from=rtf".into(),
        "--to=html".into(),
        "--output".into(),
        output.clone().into(),
        input.into(),
    ];
    sidecars.run(Tool::Pandoc, &args, cancel, None).await?;
    Ok(fs::read_to_string(output)?)
}
