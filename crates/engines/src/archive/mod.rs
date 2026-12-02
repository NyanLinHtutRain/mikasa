//! Archives: create one ZIP, TAR or TAR.GZ from the selected files and folders, or extract one.
mod entries;
mod extract;
mod unpack;
mod write;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use mikasa_core::catalog::{Family, Format};
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionValues, Registry,
};
use mikasa_core::output::Naming;

use crate::image::blocking;
use write::Progress;

const ENGINE: &str = "Archive";
const OUTPUTS: [Format; 3] = [Format::Zip, Format::Tar, Format::TarGz];

pub(crate) fn register(registry: &mut Registry) {
    for format in OUTPUTS {
        registry.register(Arc::new(CreateArchive::new(format)));
    }
    registry.register(Arc::new(extract::Extract::new()));
}

struct CreateArchive {
    format: Format,
    descriptor: OperationDescriptor,
}

impl CreateArchive {
    fn new(format: Format) -> Self {
        Self {
            format,
            descriptor: OperationDescriptor {
                id: format!("archive.{}", format.id()),
                group: OperationGroup::Convert,
                label: format.label().into(),
                icon: Family::Archive.icon().into(),
                description: String::new(),
                options: Vec::new(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            },
        }
    }
}

#[async_trait]
impl Operation for CreateArchive {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    /// Any files and folders (FR-4), including files Mikasa cannot otherwise read.
    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty()
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::Combined
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        _options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let first = inputs.first().ok_or(OpError::Unsupported)?;
        let items: Vec<PathBuf> = inputs.iter().map(|input| input.path.clone()).collect();
        let selection = blocking(ctx, move || Ok(entries::collect(&items)?)).await?;
        let naming = Naming::Named {
            name: selection.name,
            format: self.format,
        };
        let planned = ctx.planner().plan(&first.path, naming)?;
        let total = selection.total.max(1) as f32;
        let progress = Arc::new(Progress::new(ctx.cancel_token().clone()));
        let (format, output) = (self.format, planned.path().to_path_buf());
        let writer = progress.clone();
        let mut task = tokio::task::spawn_blocking(move || {
            write::write(format, &selection.entries, &output, &writer)
        });
        let mut ticks = tokio::time::interval(Duration::from_millis(250));
        let result = loop {
            tokio::select! {
                result = &mut task => break result.map_err(failed)?,
                _ = ticks.tick() => ctx.progress(progress.done() as f32 / total, None),
            }
        };
        if ctx.is_cancelled() {
            return Err(OpError::Cancelled);
        }
        result?;
        Ok(JobOutput {
            files: vec![ctx.planner().commit(planned)?],
            ..JobOutput::default()
        })
    }
}

fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: ENGINE.into(),
        details: details.to_string(),
    }
}
