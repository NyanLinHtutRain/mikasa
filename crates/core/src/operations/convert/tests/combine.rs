use super::{Behavior, FakeEngine, registry, row, source};
use crate::catalog::{CombineEngine, Format};
use crate::detect::FileInfo;
use crate::errors::OpError;
use crate::jobs::JobContext;
use crate::operations::{Grouping, OptionValue, OptionValues, Registry, convert};
use async_trait::async_trait;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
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
