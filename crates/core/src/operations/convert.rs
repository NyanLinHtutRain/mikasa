use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;

use crate::catalog::{ConversionRow, ConversionTable, Format};
use crate::detect::FileInfo;
use crate::errors::OpError;
use crate::jobs::JobContext;
use crate::output::Naming;

use super::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionField, OptionValues,
    Registry,
};

#[cfg(test)]
mod tests;

/// Registers one `convert.<format>` operation per output format in the table.
pub fn register(registry: &mut Registry, table: Arc<ConversionTable>) {
    for output in table.outputs() {
        registry.register(Arc::new(ConvertOperation::new(output, table.clone())));
    }
}

fn merged_options<'a>(rows: impl Iterator<Item = &'a ConversionRow>) -> Vec<OptionField> {
    let mut options: Vec<OptionField> = Vec::new();
    for field in rows.flat_map(|row| &row.options) {
        if !options.iter().any(|known| known.key == field.key) {
            options.push(field.clone());
        }
    }
    options
}
struct ConvertOperation {
    output: Format,
    table: Arc<ConversionTable>,
    descriptor: OperationDescriptor,
}

impl ConvertOperation {
    fn new(output: Format, table: Arc<ConversionTable>) -> Self {
        let options = merged_options(table.rows_to(output));
        let descriptor = OperationDescriptor {
            id: format!("convert.{}", output.id()),
            group: OperationGroup::Convert,
            label: output.label().into(),
            icon: output.family().icon().into(),
            options,
            editor: None,
            requires: Vec::new(),
            platforms: Vec::new(),
        };
        Self {
            output,
            table,
            descriptor,
        }
    }

    async fn convert_file(
        &self,
        ctx: &JobContext,
        input: &FileInfo,
        options: &OptionValues,
    ) -> Result<PathBuf, OpError> {
        let from = input.format.ok_or(OpError::Unsupported)?;
        let row = self
            .table
            .route(from, self.output)
            .ok_or(OpError::Unsupported)?;
        let planned = ctx
            .planner()
            .plan(&input.path, Naming::Converted(self.output))?;
        let intermediates = tempfile::tempdir()?;
        let mut current = (input.path.clone(), from);
        for (index, step) in row.steps.iter().enumerate() {
            let target = if index + 1 == row.steps.len() {
                planned.path().to_path_buf()
            } else {
                let name = format!("step-{index}.{}", step.to.extensions()[0]);
                intermediates.path().join(name)
            };
            let work = step
                .engine
                .convert(ctx, &current.0, current.1, step.to, options, &target);
            tokio::select! {
                biased;
                () = ctx.cancel_token().cancelled() => return Err(OpError::Cancelled),
                result = work => result?,
            }
            current = (target, step.to);
        }
        ctx.planner().commit(planned)
    }
}

#[async_trait]
impl Operation for ConvertOperation {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    /// Only the options of rows that convert the selected files.
    fn descriptor_for(&self, files: &[FileInfo]) -> OperationDescriptor {
        let rows = self.table.rows_to(self.output).filter(|row| {
            files
                .iter()
                .any(|file| file.format.is_some_and(|from| row.inputs.contains(&from)))
        });
        OperationDescriptor {
            options: merged_options(rows),
            ..self.descriptor.clone()
        }
    }
    /// Folders are accepted only when they have a format, such as RTFD bundles.
    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty()
            && files.iter().all(|file| {
                file.format
                    .is_some_and(|from| self.table.route(from, self.output).is_some())
            })
    }

    fn grouping(&self) -> Grouping {
        Grouping::PerFile
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let mut files = Vec::with_capacity(inputs.len());
        for input in inputs {
            files.push(self.convert_file(ctx, input, options).await?);
        }
        Ok(JobOutput {
            files,
            ..JobOutput::default()
        })
    }
}
