mod common;
#[path = "common/jobs.rs"]
mod jobs;

use mikasa_core::catalog::Format;
use mikasa_core::detect::{FileInfo, inspect};
use mikasa_core::jobs::{Job, JobStatus};
use mikasa_core::operations::{
    EngineAvailability, EngineId, OptionValue, OptionValues, Platform, Registry,
};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Tool;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// A Pages-like or Keynote-like ZIP at `path`, with `preview` stored deflated when given.
fn iwork(path: &Path, index: &str, preview: Option<&[u8]>) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file(index, stored).unwrap();
    zip.write_all(b"iwa").unwrap();
    if let Some(preview) = preview {
        let deflated = stored.compression_method(CompressionMethod::Deflated);
        zip.start_file("QuickLook/Preview.pdf", deflated).unwrap();
        zip.write_all(preview).unwrap();
    }
    zip.finish().unwrap();
}

async fn convert(to: Format, input: &Path, options: OptionValues, tools: &[Tool]) -> Job {
    let (_bin, sidecars) = common::sidecars(tools);
    let operation = format!("convert.{}", to.id());
    let settings = Settings::default();
    let mut jobs = jobs::run(sidecars, &operation, &[input], options, settings).await;
    jobs.remove(0)
}

fn files(job: Job) -> Vec<PathBuf> {
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.unwrap().files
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
fn pages_output_shows_only_on_macos_with_pages() {
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let mut engines = EngineAvailability::default();
    for engine in [EngineId::Pandoc, EngineId::Mupdf, EngineId::LibreOffice] {
        engines.set(engine, true);
    }
    let offered = |format: Format, engines: &EngineAvailability| {
        let listed = registry.for_files(&[listed(format)], Platform::current(), engines);
        listed.iter().any(|op| op.descriptor.id == "convert.pages")
    };
    let inputs = [Format::Docx, Format::Markdown, Format::Html, Format::Pdf];
    assert!(inputs.iter().all(|format| !offered(*format, &engines)));
    engines.set(EngineId::Pages, true);
    let on_mac = cfg!(target_os = "macos");
    assert!(
        inputs
            .iter()
            .all(|format| offered(*format, &engines) == on_mac)
    );
    assert!(!offered(Format::Pages, &engines));
    assert!(!offered(Format::Png, &engines));
}
#[tokio::test]
async fn pages_to_pdf_extracts_the_preview() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("letter.pages");
    let preview = b"%PDF-1.7 preview of the letter";
    iwork(&input, "Index/Document.iwa", Some(preview));
    assert_eq!(inspect(&input).format, Some(Format::Pages));
    let job = convert(Format::Pdf, &input, OptionValues::default(), &[]).await;
    let files = files(job);
    assert_eq!(files, [dir.path().join("letter.pdf")]);
    assert_eq!(fs::read(&files[0]).unwrap(), preview);
}

#[tokio::test]
async fn file_without_preview_explains_how_to_export() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("talk.key");
    iwork(&input, "Index/Slide-1.iwa", None);
    assert_eq!(inspect(&input).format, Some(Format::Keynote));
    let job = convert(Format::Pdf, &input, OptionValues::default(), &[]).await;
    assert_eq!(job.status, JobStatus::Failed);
    let message = job.error.unwrap().message;
    assert!(message.contains("Open it in Keynote"), "{message}");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn keynote_to_png_renders_each_slide_of_the_preview() {
    let dir = tempfile::tempdir().unwrap();
    let (_bin, sidecars) = common::sidecars(&[Tool::Mutool]);
    let mut args = vec!["create".to_string(), "-o".into(), "slides.pdf".into()];
    for slide in 1..=2 {
        let name = format!("s{slide}.txt");
        fs::write(dir.path().join(&name), "%%MediaBox 0 0 200 100\n").unwrap();
        args.push(name);
    }
    let status = Command::new(sidecars.path(Tool::Mutool))
        .args(&args)
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let input = dir.path().join("talk.key");
    let preview = fs::read(dir.path().join("slides.pdf")).unwrap();
    iwork(&input, "Index/Slide-1.iwa", Some(&preview));
    let mut options = OptionValues::default();
    options.insert("dpi", OptionValue::Text("72".into()));
    let job = convert(Format::Png, &input, options, &[Tool::Mutool]).await;
    let expected = ["talk-page1.png", "talk-page2.png"].map(|name| dir.path().join(name));
    let files = files(job);
    assert_eq!(files, expected);
    for file in &files {
        assert_eq!(image::image_dimensions(file).unwrap(), (200, 100));
    }
}
