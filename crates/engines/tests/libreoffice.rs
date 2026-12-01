mod common;
#[path = "common/jobs.rs"]
mod jobs;
#[path = "libreoffice/pdf.rs"]
mod pdf;
use mikasa_core::catalog::Format;
use mikasa_core::detect::{FileInfo, inspect};
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{
    EngineAvailability, EngineId, JobOutput, OptionValue, OptionValues, Platform, Registry,
};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use mikasa_engines::libreoffice::{convert, find_soffice};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use zip::ZipArchive;
const DECK: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.presentation">
<office:body><office:presentation>
<draw:page draw:name="One"><draw:frame svg:x="2cm" svg:y="2cm" svg:width="20cm" svg:height="3cm"><draw:text-box><text:p>First slide</text:p></draw:text-box></draw:frame></draw:page>
<draw:page draw:name="Two"><draw:frame svg:x="2cm" svg:y="2cm" svg:width="20cm" svg:height="3cm"><draw:text-box><text:p>Second slide</text:p></draw:text-box></draw:frame></draw:page>
<draw:page draw:name="Three"><draw:frame svg:x="2cm" svg:y="2cm" svg:width="20cm" svg:height="3cm"><draw:text-box><text:p>Third slide</text:p></draw:text-box></draw:frame></draw:page>
</office:presentation></office:body></office:document>
"#;
/// The installed LibreOffice, or `None` so the test can return early on machines without it.
fn libreoffice() -> Option<Sidecars> {
    let found = find_soffice(None);
    if found.is_none() {
        eprintln!("LibreOffice is not installed; skipping.");
    }
    found.map(|soffice| Sidecars::new(PathBuf::new()).with_soffice(Some(soffice)))
}
fn text_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(format!("{name}.txt"));
    fs::write(&path, format!("Hello from {name}.\n")).unwrap();
    path
}
/// Writes `contents` to `<dir>/<extension>/<name>.<extension>`, one folder per input so outputs never clash.
fn write_input(dir: &Path, name: &str, extension: &str, contents: &str) -> PathBuf {
    let folder = dir.join(extension);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{name}.{extension}"));
    fs::write(&path, contents).unwrap();
    path
}
/// Saves `source` as `format` with LibreOffice's `convert_to` filter, in that format's own folder.
async fn saved_as(sidecars: &Sidecars, source: &Path, format: Format, convert_to: &str) -> PathBuf {
    let extension = format.extensions()[0];
    let folder = source.parent().unwrap().join(extension);
    fs::create_dir_all(&folder).unwrap();
    let output = folder
        .join(source.file_stem().unwrap())
        .with_extension(extension);
    let cancel = CancellationToken::new();
    convert(sidecars, source, convert_to, &output, &cancel)
        .await
        .unwrap();
    assert_eq!(inspect(&output).format, Some(format));
    output
}
/// Runs `convert.<to>` on `input` and returns the job's output, checking it wrote one `to` file.
async fn conversion(sidecars: &Sidecars, input: &Path, to: Format) -> JobOutput {
    let operation = format!("convert.{}", to.id());
    let options = OptionValues::default();
    let settings = Settings::default();
    let mut jobs = jobs::run(sidecars.clone(), &operation, &[input], options, settings).await;
    let job = jobs.remove(0);
    assert_eq!(job.status, JobStatus::Done, "{input:?}: {:?}", job.error);
    let output = job.output.unwrap();
    assert_eq!(output.files.len(), 1);
    assert_eq!(output.files[0].extension().unwrap(), to.extensions()[0]);
    output
}
/// Runs `convert.<to>` on `input` and returns the one file it wrote.
async fn converted(sidecars: &Sidecars, input: &Path, to: Format) -> PathBuf {
    conversion(sidecars, input, to).await.files.remove(0)
}
async fn assert_pdf(sidecars: &Sidecars, input: &Path) {
    let output = converted(sidecars, input, Format::Pdf).await;
    assert!(
        fs::read(&output).unwrap().starts_with(b"%PDF-"),
        "{input:?}"
    );
}
fn deck(dir: &Path) -> PathBuf {
    let path = dir.join("deck.fodp");
    fs::write(&path, DECK).unwrap();
    path
}
fn listed(format: Format) -> FileInfo {
    FileInfo {
        path: PathBuf::from(format!("file.{}", format.extensions()[0])),
        name: "file".into(),
        size: 1,
        format: Some(format),
        family: Some(format.family()),
        is_dir: false,
        reason: None,
    }
}
#[test]
fn office_conversions_show_the_libreoffice_note_when_it_is_missing() {
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let engines = EngineAvailability::default();
    let missing = |format: Format, operation: &str| {
        let listed = registry.for_files(&[listed(format)], Platform::current(), &engines);
        let found = listed.iter().find(|op| op.descriptor.id == operation);
        found.unwrap().missing_engines.clone()
    };
    for format in [
        Format::Docx,
        Format::Ppt,
        Format::Xlsx,
        Format::Csv,
        Format::Tsv,
    ] {
        assert_eq!(missing(format, "convert.pdf"), [EngineId::LibreOffice]);
    }
    assert_eq!(
        missing(Format::Odp, "convert.pptx"),
        [EngineId::LibreOffice]
    );
    assert_eq!(
        missing(Format::Pptx, "convert.png"),
        [EngineId::LibreOffice]
    );
    for operation in ["convert.docx", "convert.xlsx"] {
        assert_eq!(missing(Format::Pdf, operation), [EngineId::LibreOffice]);
    }
    assert!(missing(Format::Png, "convert.pdf").is_empty());
}
#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn documents_convert_to_pdf() {
    let Some(sidecars) = libreoffice() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let source = text_file(dir.path(), "letter");
    for (format, filter) in [
        (Format::Docx, "docx:MS Word 2007 XML"),
        (Format::Odt, "odt"),
    ] {
        let input = saved_as(&sidecars, &source, format, filter).await;
        assert_pdf(&sidecars, &input).await;
    }
}
#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn slides_convert_to_pdf() {
    let Some(sidecars) = libreoffice() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let source = deck(dir.path());
    for (format, filter) in [
        (Format::Pptx, "pptx:Impress MS PowerPoint 2007 XML"),
        (Format::Ppt, "ppt:MS PowerPoint 97"),
        (Format::Odp, "odp"),
    ] {
        let input = saved_as(&sidecars, &source, format, filter).await;
        assert_pdf(&sidecars, &input).await;
    }
}
#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn slides_convert_to_one_image_per_slide() {
    if libreoffice().is_none() {
        return;
    }
    let (_bin, mutool) = common::sidecars(&[Tool::Mutool]);
    let sidecars = mutool.with_soffice(find_soffice(None));
    let dir = tempfile::tempdir().unwrap();
    let input = saved_as(
        &sidecars,
        &deck(dir.path()),
        Format::Pptx,
        "pptx:Impress MS PowerPoint 2007 XML",
    )
    .await;
    for to in [Format::Png, Format::Jpg] {
        let mut options = OptionValues::default();
        options.insert("dpi", OptionValue::Text("72".into()));
        let operation = format!("convert.{}", to.id());
        let settings = Settings::default();
        let mut jobs = jobs::run(sidecars.clone(), &operation, &[&input], options, settings).await;
        let job = jobs.remove(0);
        assert_eq!(job.status, JobStatus::Done, "{to:?}: {:?}", job.error);
        let extension = to.extensions()[0];
        let expected =
            (1..=3).map(|page| input.with_file_name(format!("deck-page{page}.{extension}")));
        assert_eq!(job.output.unwrap().files, expected.collect::<Vec<_>>());
    }
}
#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn spreadsheets_convert_to_pdf() {
    let Some(sidecars) = libreoffice() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let csv = write_input(dir.path(), "book", "csv", "Name,Amount\nÜmlaut,3\n");
    let tsv = write_input(dir.path(), "book", "tsv", "Name\tAmount\nÜmlaut\t3\n");
    for input in [&csv, &tsv] {
        assert_pdf(&sidecars, input).await;
    }
    for (format, filter) in [
        (Format::Xlsx, "xlsx:Calc MS Excel 2007 XML"),
        (Format::Xls, "xls:MS Excel 97"),
        (Format::Ods, "ods"),
    ] {
        let input = saved_as(&sidecars, &csv, format, filter).await;
        assert_pdf(&sidecars, &input).await;
    }
}
#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn old_slides_convert_to_pptx() {
    let Some(sidecars) = libreoffice() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let source = deck(dir.path());
    for (format, filter) in [(Format::Ppt, "ppt:MS PowerPoint 97"), (Format::Odp, "odp")] {
        let input = saved_as(&sidecars, &source, format, filter).await;
        let output = converted(&sidecars, &input, Format::Pptx).await;
        let mut archive = ZipArchive::new(File::open(&output).unwrap()).unwrap();
        assert!(archive.by_name("ppt/presentation.xml").is_ok(), "{input:?}");
    }
}
#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn parallel_conversions_do_not_conflict() {
    let Some(sidecars) = libreoffice() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let inputs = ["first", "second", "third"].map(|name| text_file(dir.path(), name));
    let outputs = inputs.clone().map(|input| input.with_extension("pdf"));
    let cancel = CancellationToken::new();
    let (first, second, third) = tokio::join!(
        convert(&sidecars, &inputs[0], "pdf", &outputs[0], &cancel),
        convert(&sidecars, &inputs[1], "pdf", &outputs[1], &cancel),
        convert(&sidecars, &inputs[2], "pdf", &outputs[2], &cancel),
    );
    for result in [first, second, third] {
        result.unwrap();
    }
    for output in &outputs {
        assert!(fs::read(output).unwrap().starts_with(b"%PDF-"));
    }
}
