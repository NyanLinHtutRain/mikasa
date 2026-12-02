use super::document::Document;
use crate::image::options::field;
use crate::script;
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionKind, OptionValues,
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
                description: String::new(),
                options: vec![field(ORDER, "Order", OptionKind::Order, None)],
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            }
            .described("Combine several PDFs into one."),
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
        let order = options.order(ORDER, inputs.len())?;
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
