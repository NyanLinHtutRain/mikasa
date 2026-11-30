use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;

use crate::catalog::{CombineEngine, ConversionRow, ConversionTable, Format};
use crate::detect::FileInfo;
use crate::errors::OpError;
use crate::jobs::JobContext;
use crate::output::Naming;

use super::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionField, OptionKind,
    OptionValue, OptionValues, Registry,
};

#[cfg(test)]
mod tests;

/// Toggle shown for outputs whose engine can join several inputs into one file.
pub const COMBINE_OPTION: &str = "combine";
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
fn combine_field(output: Format) -> OptionField {
    OptionField {
        key: COMBINE_OPTION.into(),
        label: format!("Combine into one {}", output.label()),
        kind: OptionKind::Toggle,
        default: Some(OptionValue::Bool(true)),
        visible_if: None,
    }
}
fn same_engine(a: &Arc<dyn CombineEngine>, b: &Arc<dyn CombineEngine>) -> bool {
    std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b))
}
struct ConvertOperation {
    output: Format,
    table: Arc<ConversionTable>,
    descriptor: OperationDescriptor,
}

impl ConvertOperation {
    fn new(output: Format, table: Arc<ConversionTable>) -> Self {
        let mut options = merged_options(table.rows_to(output));
        if table.rows_to(output).any(|row| row.combine.is_some()) {
            options.insert(0, combine_field(output));
        }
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
    /// The one engine that can join all of `files`, if there is one.
    fn combiner(&self, files: &[FileInfo]) -> Option<&Arc<dyn CombineEngine>> {
        let mut combiners = files.iter().map(|file| {
            let row = self.table.route(file.format?, self.output)?;
            row.combine.as_ref()
        });
        let first = combiners.next()??;
        combiners
            .all(|other| other.is_some_and(|other| same_engine(other, first)))
            .then_some(first)
    }
    fn combines(&self, files: &[FileInfo], options: &OptionValues) -> bool {
        files.len() > 1
            && options.flag(COMBINE_OPTION) == Some(true)
            && self.combiner(files).is_some()
    }
    async fn combine_files(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<PathBuf, OpError> {
        let combiner = self.combiner(inputs).ok_or(OpError::Unsupported)?;
        let sources = inputs
            .iter()
            .map(|input| {
                Ok((
                    input.path.clone(),
                    input.format.ok_or(OpError::Unsupported)?,
                ))
            })
            .collect::<Result<Vec<_>, OpError>>()?;
        let naming = Naming::Combined {
            suffix: "combined",
            format: self.output,
        };
        let planned = ctx.planner().plan(&inputs[0].path, naming)?;
        let work = combiner.combine(ctx, &sources, self.output, options, planned.path());
        tokio::select! {
            biased;
            () = ctx.cancel_token().cancelled() => return Err(OpError::Cancelled),
            result = work => result?,
        }
        ctx.planner().commit(planned)
    }
}

#[async_trait]
impl Operation for ConvertOperation {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    /// Only the options of rows that convert the selected files, and the combine toggle
    /// when several selected files can be joined.
    fn descriptor_for(&self, files: &[FileInfo]) -> OperationDescriptor {
        let rows = self.table.rows_to(self.output).filter(|row| {
            files
                .iter()
                .any(|file| file.format.is_some_and(|from| row.inputs.contains(&from)))
        });
        let mut options = merged_options(rows);
        if files.len() > 1 && self.combiner(files).is_some() {
            options.insert(0, combine_field(self.output));
        }
        OperationDescriptor {
            options,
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

    fn grouping(&self, files: &[FileInfo], options: &OptionValues) -> Grouping {
        if self.combines(files, options) {
            Grouping::Combined
        } else {
            Grouping::PerFile
        }
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        if self.combines(inputs, options) {
            let file = self.combine_files(ctx, inputs, options).await?;
            return Ok(JobOutput {
                files: vec![file],
                ..JobOutput::default()
            });
        }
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
