use super::document::Document;
use crate::image::options::field;
use crate::script;
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionKind, OptionValue,
    OptionValues,
};
use mikasa_core::output::Naming;
use mikasa_core::sidecar::Tool;
use std::ffi::OsString;
const ORDER: &str = "order";
const SCRIPT: &str = include_str!("merge.js");
/// Joins several PDFs into one, in the order the user chose.
pub(super) struct Merge {
    descriptor: OperationDescriptor,
}
impl Merge {
    pub(super) fn new() -> Self {
        Self {
            descriptor: OperationDescriptor {
                id: "pdf.merge".into(),
                group: OperationGroup::Tools,
                label: "Merge".into(),
                icon: "Combine".into(),
                options: vec![field(ORDER, "Order", OptionKind::Order, None)],
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            },
        }
    }
}
#[async_trait]
impl Operation for Merge {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }
    fn accepts(&self, files: &[FileInfo]) -> bool {
        files.len() > 1 && files.iter().all(|file| file.format == Some(Format::Pdf))
    }
    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::Combined
    }
    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let order = order(options.get(ORDER), inputs.len())?;
        let script = script::write(SCRIPT, ".js")?;
        let first = &inputs[order[0]].path;
        let naming = Naming::Combined {
            suffix: "merged",
            format: Format::Pdf,
        };
        let planned = ctx.planner().plan(first, naming)?;
        let mut args: Vec<OsString> = vec!["run".into(), script.path().into()];
        args.push(planned.path().into());
        for (done, index) in order.into_iter().enumerate() {
            let path = &inputs[index].path;
            let (document, _) = Document::open(ctx, path).await?;
            args.push(path.into());
            args.push(document.password().unwrap_or_default().into());
            ctx.progress(done as f32 / inputs.len() as f32, None);
        }
        let sidecars = ctx.sidecars();
        sidecars
            .run(Tool::Mutool, &args, ctx.cancel_token(), None)
            .await?;
        Ok(JobOutput {
            files: vec![ctx.planner().commit(planned)?],
            ..JobOutput::default()
        })
    }
}
/// The input indexes in merge order; `value` must list each of the `count` inputs once.
fn order(value: Option<&OptionValue>, count: usize) -> Result<Vec<usize>, OpError> {
    let Some(OptionValue::Order(indexes)) = value else {
        return Err(invalid_order());
    };
    let order: Vec<usize> = indexes.iter().map(|&index| index as usize).collect();
    let mut sorted = order.clone();
    sorted.sort_unstable();
    if count == 0 || !sorted.into_iter().eq(0..count) {
        return Err(invalid_order());
    }
    Ok(order)
}
fn invalid_order() -> OpError {
    OpError::InvalidOptions("Order must list each file once. Choose the files again.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_lists_every_input_once() {
        let value = OptionValue::Order(vec![2, 0, 1]);
        assert_eq!(order(Some(&value), 3).unwrap(), [2, 0, 1]);
        for wrong in [vec![0, 1], vec![0, 1, 3], vec![]] {
            let value = OptionValue::Order(wrong);
            assert!(order(Some(&value), 3).is_err());
        }
        assert!(order(None, 2).is_err());
    }
}
