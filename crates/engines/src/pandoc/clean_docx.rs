use super::{docx_borders, failed};
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    EngineId, Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionValues,
};
use mikasa_core::output::Naming;
use mikasa_core::sidecar::Tool;
use std::ffi::OsString;
/// Saves cleaned Clean Paste HTML as a Word file. It runs only from the Clean Paste screen.
pub struct CleanDocx {
    descriptor: OperationDescriptor,
}
impl CleanDocx {
    pub fn new() -> Self {
        Self {
            descriptor: OperationDescriptor {
                id: "clean.docx".into(),
                group: OperationGroup::Tools,
                label: "Save as Word".into(),
                icon: "FileText".into(),
                description: String::new(),
                options: Vec::new(),
                editor: None,
                requires: vec![EngineId::Pandoc],
                platforms: Vec::new(),
            },
        }
    }
}
impl Default for CleanDocx {
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl Operation for CleanDocx {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }
    fn accepts(&self, files: &[FileInfo]) -> bool {
        matches!(files, [file] if file.format == Some(Format::Html))
    }
    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::PerFile
    }
    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        _options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let input = inputs.first().ok_or(OpError::Unsupported)?;
        let planned = ctx
            .planner()
            .plan(&input.path, Naming::Converted(Format::Docx))?;
        let args: Vec<OsString> = vec![
            "--sandbox".into(),
            "--from=html".into(),
            "--to=docx".into(),
            "--output".into(),
            planned.path().into(),
            "--".into(),
            input.path.clone().into(),
        ];
        ctx.sidecars()
            .run(Tool::Pandoc, &args, ctx.cancel_token(), None)
            .await?;
        let target = planned.path().to_path_buf();
        tokio::task::spawn_blocking(move || docx_borders::add(&target))
            .await
            .map_err(failed)??;
        let output = ctx.planner().commit(planned)?;
        Ok(JobOutput {
            files: vec![output],
            ..JobOutput::default()
        })
    }
}
