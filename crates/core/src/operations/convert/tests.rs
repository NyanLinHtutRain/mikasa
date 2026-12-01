use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::catalog::{ConversionRow, ConversionTable, ConvertEngine, Family, Format, Part, Step};
use crate::detect::FileInfo;
use crate::errors::OpError;
use crate::jobs::JobContext;
use crate::operations::{
    EngineAvailability, EngineId, OperationGroup, OptionField, OptionKind, OptionValues, Platform,
    Registry, convert,
};
mod combine;

enum Behavior {
    Write,
    Fail,
    Hang,
}

/// Writes its name to the output first, then succeeds, fails or hangs until cancelled.
struct FakeEngine {
    name: &'static str,
    behavior: Behavior,
    calls: Mutex<Vec<(PathBuf, PathBuf)>>,
}

impl FakeEngine {
    fn new(name: &'static str, behavior: Behavior) -> Arc<Self> {
        Arc::new(Self {
            name,
            behavior,
            calls: Mutex::default(),
        })
    }

    fn calls(&self) -> Vec<(PathBuf, PathBuf)> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl ConvertEngine for FakeEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        _from: Format,
        _to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        self.calls
            .lock()
            .unwrap()
            .push((input.to_path_buf(), output.to_path_buf()));
        fs::write(output, self.name)?;
        match self.behavior {
            Behavior::Write => Ok(()),
            Behavior::Fail => Err(OpError::EngineFailed {
                engine: self.name.into(),
                details: "boom".into(),
            }),
            Behavior::Hang => {
                ctx.cancel_token().cancel();
                std::future::pending().await
            }
        }
    }
}

fn row(inputs: &[Format], steps: &[(&Arc<FakeEngine>, Format)]) -> ConversionRow {
    ConversionRow {
        inputs: inputs.to_vec(),
        output: steps.last().unwrap().1,
        steps: steps
            .iter()
            .map(|(engine, to)| Step {
                engine: Arc::<FakeEngine>::clone(engine),
                to: *to,
            })
            .collect(),
        options: Vec::new(),
        combine: None,
    }
}

fn registry(rows: Vec<ConversionRow>) -> Registry {
    let mut table = ConversionTable::default();
    for row in rows {
        table.add(row);
    }
    let mut registry = Registry::default();
    convert::register(&mut registry, Arc::new(table));
    registry
}

fn source(dir: &Path, name: &str, format: Format) -> FileInfo {
    let path = dir.join(name);
    fs::write(&path, b"original").unwrap();
    FileInfo {
        path,
        name: name.into(),
        size: 8,
        format: Some(format),
        family: Some(format.family()),
        is_dir: false,
        reason: None,
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

async fn run(
    registry: &Registry,
    id: &str,
    dir: &Path,
    input: FileInfo,
) -> Result<Vec<PathBuf>, OpError> {
    let ctx = JobContext::for_test(dir);
    let operation = registry.get(id).unwrap();
    let output = operation
        .run(&ctx, &[input], &OptionValues::default())
        .await?;
    Ok(output.files)
}

#[tokio::test]
async fn single_step_route_writes_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let engine = FakeEngine::new("image", Behavior::Write);
    let registry = registry(vec![row(&[Format::Png], &[(&engine, Format::Jpg)])]);
    let input = source(dir.path(), "photo.png", Format::Png);
    let files = run(&registry, "convert.jpg", dir.path(), input)
        .await
        .unwrap();
    assert_eq!(files, [dir.path().join("photo.jpg")]);
    assert_eq!(fs::read_to_string(&files[0]).unwrap(), "image");
    assert_eq!(engine.calls()[0].0, dir.path().join("photo.png"));
    assert_eq!(names(dir.path()), ["photo.jpg", "photo.png"]);
}

#[tokio::test]
async fn chained_route_passes_the_intermediate_and_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    let office = FakeEngine::new("office", Behavior::Write);
    let pdf = FakeEngine::new("pdf", Behavior::Write);
    let registry = registry(vec![row(
        &[Format::Pptx],
        &[(&office, Format::Pdf), (&pdf, Format::Png)],
    )]);
    let input = source(dir.path(), "slides.pptx", Format::Pptx);
    let files = run(&registry, "convert.png", dir.path(), input)
        .await
        .unwrap();
    assert_eq!(files, [dir.path().join("slides.png")]);
    assert_eq!(fs::read_to_string(&files[0]).unwrap(), "pdf");
    let intermediate = &office.calls()[0].1;
    assert_eq!(&pdf.calls()[0].0, intermediate);
    assert_eq!(intermediate.extension().unwrap(), "pdf");
    assert!(!intermediate.parent().unwrap().exists());
    assert_eq!(names(dir.path()), ["slides.png", "slides.pptx"]);
}

#[tokio::test]
async fn failed_step_leaves_no_intermediates_or_output() {
    let dir = tempfile::tempdir().unwrap();
    let office = FakeEngine::new("office", Behavior::Write);
    let pdf = FakeEngine::new("pdf", Behavior::Fail);
    let registry = registry(vec![row(
        &[Format::Pptx],
        &[(&office, Format::Pdf), (&pdf, Format::Png)],
    )]);
    let input = source(dir.path(), "slides.pptx", Format::Pptx);
    let result = run(&registry, "convert.png", dir.path(), input).await;
    assert!(matches!(result, Err(OpError::EngineFailed { .. })));
    assert!(!office.calls()[0].1.parent().unwrap().exists());
    assert_eq!(names(dir.path()), ["slides.pptx"]);
}

#[tokio::test]
async fn cancelled_step_leaves_no_intermediates_or_output() {
    let dir = tempfile::tempdir().unwrap();
    let office = FakeEngine::new("office", Behavior::Write);
    let pdf = FakeEngine::new("pdf", Behavior::Hang);
    let registry = registry(vec![row(
        &[Format::Pptx],
        &[(&office, Format::Pdf), (&pdf, Format::Png)],
    )]);
    let input = source(dir.path(), "slides.pptx", Format::Pptx);
    let result = run(&registry, "convert.png", dir.path(), input).await;
    assert!(matches!(result, Err(OpError::Cancelled)));
    assert!(!office.calls()[0].1.parent().unwrap().exists());
    assert_eq!(names(dir.path()), ["slides.pptx"]);
}

/// Writes an empty output and asks the job to note that it is a draft.
struct NotingEngine;
#[async_trait]
impl ConvertEngine for NotingEngine {
    async fn convert(
        &self,
        _ctx: &JobContext,
        _input: &Path,
        _from: Format,
        _to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        fs::write(output, b"")?;
        Ok(())
    }
    fn note(&self, _to: Format) -> Option<&'static str> {
        Some("This is a draft.")
    }
}
#[tokio::test]
async fn engine_notes_go_with_the_result() {
    let dir = tempfile::tempdir().unwrap();
    let plain = FakeEngine::new("plain", Behavior::Write);
    let mut table = ConversionTable::default();
    table.add(row(&[Format::Png], &[(&plain, Format::Jpg)]));
    table.add(ConversionRow {
        inputs: vec![Format::Pdf],
        output: Format::Jpg,
        steps: vec![Step {
            engine: Arc::new(NotingEngine),
            to: Format::Jpg,
        }],
        options: Vec::new(),
        combine: None,
    });
    let mut registry = Registry::default();
    convert::register(&mut registry, Arc::new(table));
    let operation = registry.get("convert.jpg").unwrap();
    let ctx = JobContext::for_test(dir.path());
    let options = OptionValues::default();
    let mut text = Vec::new();
    for (name, format) in [("photo.png", Format::Png), ("scan.pdf", Format::Pdf)] {
        let input = source(dir.path(), name, format);
        text.push(operation.run(&ctx, &[input], &options).await.unwrap().text);
    }
    assert_eq!(text, [None, Some("This is a draft.".into())]);
}
/// Writes one file per listed page number, containing that number.
struct PagedEngine(Vec<u32>);

#[async_trait]
impl ConvertEngine for PagedEngine {
    async fn convert(
        &self,
        _ctx: &JobContext,
        _input: &Path,
        _from: Format,
        _to: Format,
        _options: &OptionValues,
        _output: &Path,
    ) -> Result<(), OpError> {
        Err(OpError::Unsupported)
    }

    fn writes_pages(&self, _to: Format) -> bool {
        true
    }

    async fn convert_pages(
        &self,
        _ctx: &JobContext,
        _input: &Path,
        _from: Format,
        to: Format,
        _options: &OptionValues,
        folder: &Path,
    ) -> Result<Vec<(Part, PathBuf)>, OpError> {
        let mut pages = Vec::new();
        for number in &self.0 {
            let path = folder.join(format!("{number}.{}", to.extensions()[0]));
            fs::write(&path, number.to_string())?;
            pages.push((Part::Page(*number), path));
        }
        Ok(pages)
    }
}

fn paged_registry(pages: &[u32]) -> Registry {
    registry(vec![ConversionRow {
        inputs: vec![Format::Pdf],
        output: Format::Png,
        steps: vec![Step {
            engine: Arc::new(PagedEngine(pages.to_vec())),
            to: Format::Png,
        }],
        options: Vec::new(),
        combine: None,
    }])
}

#[tokio::test]
async fn paged_output_writes_one_numbered_file_per_page() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), "report.pdf", Format::Pdf);
    let files = run(&paged_registry(&[2, 3]), "convert.png", dir.path(), input)
        .await
        .unwrap();
    let expected = ["report-page2.png", "report-page3.png"].map(|name| dir.path().join(name));
    assert_eq!(files, expected);
    assert_eq!(fs::read_to_string(&files[1]).unwrap(), "3");
    assert_eq!(
        names(dir.path()),
        ["report-page2.png", "report-page3.png", "report.pdf"]
    );
}

#[tokio::test]
async fn single_page_output_keeps_the_converted_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), "report.pdf", Format::Pdf);
    let files = run(&paged_registry(&[4]), "convert.png", dir.path(), input)
        .await
        .unwrap();
    assert_eq!(files, [dir.path().join("report.png")]);
}

#[test]
fn accepts_only_when_every_input_has_a_route() {
    let dir = tempfile::tempdir().unwrap();
    let engine = FakeEngine::new("image", Behavior::Write);
    let registry = registry(vec![row(&[Format::Png], &[(&engine, Format::Jpg)])]);
    let operation = registry.get("convert.jpg").unwrap();
    let png = source(dir.path(), "a.png", Format::Png);
    let mp4 = source(dir.path(), "b.mp4", Format::Mp4);
    let folder = FileInfo {
        format: None,
        family: None,
        is_dir: true,
        ..png.clone()
    };
    assert!(operation.accepts(std::slice::from_ref(&png)));
    assert!(!operation.accepts(&[png.clone(), mp4]));
    assert!(!operation.accepts(&[png, folder]));
    assert!(!operation.accepts(&[]));
}

fn option(key: &str, label: &str) -> OptionField {
    OptionField {
        key: key.into(),
        label: label.into(),
        kind: OptionKind::Toggle,
        default: None,
        visible_if: None,
    }
}

#[test]
fn one_descriptor_per_output_with_merged_options() {
    let engine = FakeEngine::new("image", Behavior::Write);
    let mut png_to_jpg = row(&[Format::Png], &[(&engine, Format::Jpg)]);
    png_to_jpg.options = vec![option("quality", "Quality")];
    let mut heic_to_jpg = row(&[Format::Heic], &[(&engine, Format::Jpg)]);
    heic_to_jpg.options = vec![option("quality", "Other"), option("strip", "Strip")];
    let png_to_webp = row(&[Format::Png], &[(&engine, Format::Webp)]);
    let registry = registry(vec![png_to_jpg, png_to_webp, heic_to_jpg]);

    let jpg = registry.get("convert.jpg").unwrap();
    let descriptor = jpg.descriptor();
    assert_eq!(descriptor.group, OperationGroup::Convert);
    assert_eq!(descriptor.label, "JPG");
    assert_eq!(descriptor.icon, Family::Image.icon());
    let options: Vec<_> = descriptor
        .options
        .iter()
        .map(|field| (field.key.as_str(), field.label.as_str()))
        .collect();
    assert_eq!(options, [("quality", "Quality"), ("strip", "Strip")]);
    assert!(registry.get("convert.webp").is_some());
    assert!(registry.get("convert.heic").is_none());
}
#[test]
fn listed_options_follow_the_selected_formats() {
    let engine = FakeEngine::new("image", Behavior::Write);
    let mut png_to_jpg = row(&[Format::Png], &[(&engine, Format::Jpg)]);
    png_to_jpg.options = vec![option("quality", "Quality")];
    let mut svg_to_jpg = row(&[Format::Svg], &[(&engine, Format::Jpg)]);
    svg_to_jpg.options = vec![option("quality", "Quality"), option("width", "Width")];
    let jpg = registry(vec![png_to_jpg, svg_to_jpg])
        .get("convert.jpg")
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let png = source(dir.path(), "a.png", Format::Png);
    let svg = source(dir.path(), "b.svg", Format::Svg);
    let keys = |files: &[FileInfo]| -> Vec<String> {
        let descriptor = jpg.descriptor_for(files);
        descriptor
            .options
            .into_iter()
            .map(|field| field.key)
            .collect()
    };
    assert_eq!(keys(std::slice::from_ref(&png)), ["quality"]);
    assert_eq!(keys(&[png, svg]), ["quality", "width"]);
}

struct NeedsOffice;
#[async_trait]
impl ConvertEngine for NeedsOffice {
    async fn convert(
        &self,
        _ctx: &JobContext,
        _input: &Path,
        _from: Format,
        _to: Format,
        _options: &OptionValues,
        _output: &Path,
    ) -> Result<(), OpError> {
        Err(OpError::EngineMissing(EngineId::LibreOffice))
    }
    fn requires(&self) -> Option<EngineId> {
        Some(EngineId::LibreOffice)
    }
}
#[test]
fn missing_engines_follow_the_selected_formats() {
    let image = FakeEngine::new("image", Behavior::Write);
    let office = ConversionRow {
        steps: vec![Step {
            engine: Arc::new(NeedsOffice),
            to: Format::Pdf,
        }],
        ..row(&[Format::Docx], &[(&image, Format::Pdf)])
    };
    let registry = registry(vec![office, row(&[Format::Png], &[(&image, Format::Pdf)])]);
    let dir = tempfile::tempdir().unwrap();
    let docx = source(dir.path(), "a.docx", Format::Docx);
    let png = source(dir.path(), "b.png", Format::Png);
    let engines = EngineAvailability::default();
    let missing = |files: &[FileInfo]| {
        let listed = registry.for_files(files, Platform::current(), &engines);
        listed[0].missing_engines.clone()
    };
    assert_eq!(
        missing(std::slice::from_ref(&docx)),
        [EngineId::LibreOffice]
    );
    assert!(missing(std::slice::from_ref(&png)).is_empty());
    assert_eq!(missing(&[png, docx]), [EngineId::LibreOffice]);
}
