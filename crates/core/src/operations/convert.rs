use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;

use crate::catalog::{CombineEngine, ConversionRow, ConversionTable, Format, Part};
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
async fn cancellable<T>(
    ctx: &JobContext,
    work: impl Future<Output = Result<T, OpError>>,
) -> Result<T, OpError> {
    tokio::select! {
        biased;
        () = ctx.cancel_token().cancelled() => Err(OpError::Cancelled),
        result = work => result,
    }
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
            description: String::new(),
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
    ) -> Result<Vec<PathBuf>, OpError> {
        let from = input.format.ok_or(OpError::Unsupported)?;
        let row = self
            .table
            .route(from, self.output)
            .ok_or(OpError::Unsupported)?;
        let (last, earlier) = row.steps.split_last().ok_or(OpError::Unsupported)?;
        let paged = last.engine.writes_pages(last.to);
        let planned = if paged {
            None
        } else {
            let naming = Naming::Converted(self.output);
            Some(ctx.planner().plan(&input.path, naming)?)
        };
        let intermediates = tempfile::tempdir()?;
        let mut current = (input.path.clone(), from);
        for (index, step) in earlier.iter().enumerate() {
            let name = format!("step-{index}.{}", step.to.extensions()[0]);
            let target = intermediates.path().join(name);
            let work = step
                .engine
                .convert(ctx, &current.0, current.1, step.to, options, &target);
            cancellable(ctx, work).await?;
            current = (target, step.to);
        }
        let (input_path, input_format) = &current;
        let Some(planned) = planned else {
            let folder = intermediates.path().join("pages");
            tokio::fs::create_dir(&folder).await?;
            let work = last.engine.convert_pages(
                ctx,
                input_path,
                *input_format,
                last.to,
                options,
                &folder,
            );
            let pages = cancellable(ctx, work).await?;
            return self.commit_pages(ctx, &input.path, pages).await;
        };
        let work = last.engine.convert(
            ctx,
            input_path,
            *input_format,
            last.to,
            options,
            planned.path(),
        );
        cancellable(ctx, work).await?;
        Ok(vec![ctx.planner().commit(planned)?])
    }

    /// Copies page or sheet files next to `source`; a single part keeps the plain converted name.
    async fn commit_pages(
        &self,
        ctx: &JobContext,
        source: &Path,
        pages: Vec<(Part, PathBuf)>,
    ) -> Result<Vec<PathBuf>, OpError> {
        let single = pages.len() == 1;
        let mut planned = Vec::with_capacity(pages.len());
        for (part, page) in pages {
            let format = self.output;
            let naming = match part {
                _ if single => Naming::Converted(format),
                Part::Page(number) => Naming::Page { number, format },
                Part::Sheet(name) => Naming::Sheet { name, format },
            };
            let output = ctx.planner().plan(source, naming)?;
            tokio::fs::copy(&page, output.path()).await?;
            planned.push(output);
        }
        planned
            .into_iter()
            .map(|output| ctx.planner().commit(output))
            .collect()
    }

    /// The notes of the engines converting `inputs`, one per line.
    fn note(&self, inputs: &[FileInfo]) -> Option<String> {
        let mut notes: Vec<&str> = Vec::new();
        let rows = inputs
            .iter()
            .filter_map(|input| self.table.route(input.format?, self.output));
        for step in rows.flat_map(|row| &row.steps) {
            if let Some(note) = step.engine.note(step.to)
                && !notes.contains(&note)
            {
                notes.push(note);
            }
        }
        (!notes.is_empty()).then(|| notes.join("\n"))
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
        cancellable(ctx, work).await?;
        ctx.planner().commit(planned)
    }
}

#[async_trait]
impl Operation for ConvertOperation {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    /// Only the options and engines of rows that convert the selected files, and the
    /// combine toggle when several selected files can be joined.
    fn descriptor_for(&self, files: &[FileInfo]) -> OperationDescriptor {
        let rows = self.table.rows_to(self.output).filter(|row| {
            files
                .iter()
                .any(|file| file.format.is_some_and(|from| row.inputs.contains(&from)))
        });
        let rows: Vec<&ConversionRow> = rows.collect();
        let mut options = merged_options(rows.iter().copied());
        if files.len() > 1 && self.combiner(files).is_some() {
            options.insert(0, combine_field(self.output));
        }
        let mut requires = Vec::new();
        for engine in rows
            .iter()
            .flat_map(|row| &row.steps)
            .filter_map(|step| step.engine.requires())
        {
            if !requires.contains(&engine) {
                requires.push(engine);
            }
        }
        OperationDescriptor {
            options,
            requires,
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
            files.extend(self.convert_file(ctx, input, options).await?);
        }
        Ok(JobOutput {
            files,
            text: self.note(inputs),
            ..JobOutput::default()
        })
    }
}
