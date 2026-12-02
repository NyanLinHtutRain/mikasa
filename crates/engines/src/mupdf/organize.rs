use super::document::Document;
use super::failed;
use crate::script;
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::edit::PageEdit;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    EditorKind, Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionField,
    OptionKind, OptionValues,
};
use mikasa_core::output::Naming;

const EDIT: &str = "edit";
const SCRIPT: &str = include_str!("organize.js");

/// Reorders, deletes, rotates and extracts the pages of one PDF from the page organizer's spec.
pub(super) struct Organize {
    descriptor: OperationDescriptor,
}

impl Organize {
    pub(super) fn new() -> Self {
        let edit = OptionField {
            key: EDIT.into(),
            label: "Pages".into(),
            kind: OptionKind::Edit {
                editor: EditorKind::Pages,
            },
            default: None,
            visible_if: None,
        };
        Self {
            descriptor: OperationDescriptor {
                id: "pdf.organize".into(),
                group: OperationGroup::Tools,
                label: "Organize pages".into(),
                icon: "LayoutGrid".into(),
                description: String::new(),
                options: vec![edit],
                editor: Some(EditorKind::Pages),
                requires: Vec::new(),
                platforms: Vec::new(),
            }
            .described("Reorder, delete and rotate PDF pages."),
        }
    }
}

#[async_trait]
impl Operation for Organize {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        matches!(files, [file] if file.format == Some(Format::Pdf))
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::PerFile
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let [input] = inputs else {
            return Err(OpError::Unsupported);
        };
        let (document, count) = Document::open(ctx, &input.path).await?;
        let edit = PageEdit::parse(options.get(EDIT), count)?;
        let spec = serde_json::to_string(&edit).map_err(failed)?;
        let script = script::write(SCRIPT, ".js")?;
        let naming = Naming::Suffixed {
            suffix: "organized",
            format: Format::Pdf,
        };
        let planned = ctx.planner().plan(&input.path, naming)?;
        let args = vec![planned.path().into(), spec.into()];
        document.run_script(script.path(), args, None).await?;
        Ok(JobOutput {
            files: vec![ctx.planner().commit(planned)?],
            ..JobOutput::default()
        })
    }
}
