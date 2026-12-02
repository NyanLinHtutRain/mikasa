//! Document tidy: a clean copy of DOCX, ODT, Markdown and HTML, cleaned by `mikasa-clean`.
mod footnotes;
mod office;
mod reference;
mod text;

use crate::image::blocking;
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionValues, Registry,
};
use mikasa_core::output::Naming;
use std::fs;
use std::sync::Arc;

const FORMATS: [Format; 4] = [Format::Docx, Format::Odt, Format::Markdown, Format::Html];

pub(crate) fn register(registry: &mut Registry) {
    registry.register(Arc::new(Tidy::new()));
}

struct Tidy {
    descriptor: OperationDescriptor,
}

impl Tidy {
    fn new() -> Self {
        Self {
            descriptor: OperationDescriptor {
                id: "doc.tidy".into(),
                group: OperationGroup::Tools,
                label: "Tidy".into(),
                icon: "Sparkles".into(),
                description: String::new(),
                options: Vec::new(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            }
            .described("Write a clean copy without stray colors, fonts and spacing."),
        }
    }
}

#[async_trait]
impl Operation for Tidy {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty()
            && files
                .iter()
                .all(|file| file.format.is_some_and(|format| FORMATS.contains(&format)))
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
        let [input] = inputs else {
            return Err(OpError::Unsupported);
        };
        let format = input.format.ok_or(OpError::Unsupported)?;
        let naming = Naming::Suffixed {
            suffix: "tidy",
            format,
        };
        let planned = ctx.planner().plan(&input.path, naming)?;
        if matches!(format, Format::Docx | Format::Odt) {
            let font = ctx.settings().clean_font.clone();
            office::tidy(ctx, &input.path, format, font.as_deref(), planned.path()).await?;
        } else {
            let (source, output) = (input.path.clone(), planned.path().to_path_buf());
            blocking(ctx, move || {
                let content = String::from_utf8_lossy(&fs::read(&source)?).into_owned();
                let clean = match format {
                    Format::Markdown => text::markdown(&content),
                    _ => text::html(&content, &source),
                };
                Ok(fs::write(output, clean)?)
            })
            .await?;
        }
        Ok(JobOutput {
            files: vec![ctx.planner().commit(planned)?],
            ..JobOutput::default()
        })
    }
}
