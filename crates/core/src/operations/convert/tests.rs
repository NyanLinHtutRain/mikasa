use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::catalog::{
    CombineEngine, ConversionRow, ConversionTable, ConvertEngine, Family, Format, Step,
};
use crate::detect::FileInfo;
use crate::errors::OpError;
use crate::jobs::JobContext;
use crate::operations::{
    Grouping, OperationGroup, OptionField, OptionKind, OptionValue, OptionValues, Registry, convert,
};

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

/// Writes the names of its inputs, one per line.
#[derive(Default)]
struct FakeCombiner;
#[async_trait]
impl CombineEngine for FakeCombiner {
    async fn combine(
        &self,
        _ctx: &JobContext,
        inputs: &[(PathBuf, Format)],
        _to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let names: Vec<String> = inputs
            .iter()
            .map(|(path, _)| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        fs::write(output, names.join("\n"))?;
        Ok(())
    }
}
fn combined_registry(combiner: &Arc<FakeCombiner>) -> Registry {
    let engine = FakeEngine::new("image", Behavior::Write);
    let mut png = row(&[Format::Png], &[(&engine, Format::Pdf)]);
    png.combine = Some(Arc::<FakeCombiner>::clone(combiner));
    let mut jpg = row(&[Format::Jpg], &[(&engine, Format::Pdf)]);
    jpg.combine = Some(Arc::<FakeCombiner>::clone(combiner));
    let docx = row(&[Format::Docx], &[(&engine, Format::Pdf)]);
    registry(vec![png, jpg, docx])
}
fn combine(on: bool) -> OptionValues {
    let mut options = OptionValues::default();
    options.insert(convert::COMBINE_OPTION, OptionValue::Bool(on));
    options
}
#[tokio::test]
async fn combined_inputs_become_one_file_in_selection_order() {
    let dir = tempfile::tempdir().unwrap();
    let registry = combined_registry(&Arc::default());
    let operation = registry.get("convert.pdf").unwrap();
    let inputs = [
        source(dir.path(), "b.png", Format::Png),
        source(dir.path(), "a.jpg", Format::Jpg),
    ];
    assert_eq!(
        operation.grouping(&inputs, &combine(true)),
        Grouping::Combined
    );
    let ctx = JobContext::for_test(dir.path());
    let output = operation.run(&ctx, &inputs, &combine(true)).await.unwrap();
    assert_eq!(output.files, [dir.path().join("b-combined.pdf")]);
    assert_eq!(
        fs::read_to_string(&output.files[0]).unwrap(),
        "b.png\na.jpg"
    );
}
#[test]
fn combining_needs_the_toggle_several_files_and_one_combiner() {
    let dir = tempfile::tempdir().unwrap();
    let registry = combined_registry(&Arc::default());
    let operation = registry.get("convert.pdf").unwrap();
    let png = source(dir.path(), "a.png", Format::Png);
    let jpg = source(dir.path(), "b.jpg", Format::Jpg);
    let docx = source(dir.path(), "c.docx", Format::Docx);
    let pair = [png.clone(), jpg];
    assert_eq!(
        operation.grouping(&pair, &combine(false)),
        Grouping::PerFile
    );
    let single = [png.clone()];
    assert_eq!(
        operation.grouping(&single, &combine(true)),
        Grouping::PerFile
    );
    let mixed = [png, docx];
    assert_eq!(
        operation.grouping(&mixed, &combine(true)),
        Grouping::PerFile
    );
    let keys = |files: &[FileInfo]| -> Vec<String> {
        let descriptor = operation.descriptor_for(files);
        descriptor
            .options
            .into_iter()
            .map(|field| field.key)
            .collect()
    };
    assert_eq!(keys(&pair), [convert::COMBINE_OPTION]);
    assert!(keys(&single).is_empty());
    assert!(keys(&mixed).is_empty());
    let label = &operation.descriptor().options[0].label;
    assert_eq!(label, "Combine into one PDF");
}
