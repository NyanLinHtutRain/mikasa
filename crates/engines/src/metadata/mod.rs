//! The Metadata tool: view, edit or remove metadata, dispatched to a backend by file family.
mod changes;
mod image;
mod strip;

use crate::image::options::{field, select, shown_when};
use async_trait::async_trait;
use changes::Changes;
use mikasa_core::catalog::{Family, Format};
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionField, OptionKind,
    OptionValue, OptionValues, Registry,
};
use mikasa_core::output::Naming;
use std::sync::Arc;

const ACTION: &str = "action";
const VIEW: &str = "view";
const EDIT: &str = "edit";
const REMOVE: &str = "remove";
const NO_METADATA: &str = "This file has no metadata.";

pub(crate) fn register(registry: &mut Registry) {
    registry.register(Arc::new(Metadata::new()));
}

/// The engine that reads and writes one family's metadata.
#[derive(Clone, Copy)]
enum Backend {
    Image,
}

impl Backend {
    fn for_format(format: Format) -> Option<Self> {
        match format.family() {
            Family::Image if image::FORMATS.contains(&format) => Some(Backend::Image),
            _ => None,
        }
    }

    async fn view(
        self,
        input: &FileInfo,
        format: Format,
    ) -> Result<Vec<(String, String)>, OpError> {
        match self {
            Backend::Image => Ok(image::view(&tokio::fs::read(&input.path).await?, format)),
        }
    }

    async fn write(
        self,
        input: &FileInfo,
        format: Format,
        changes: Option<&Changes>,
    ) -> Result<Vec<u8>, OpError> {
        let data = tokio::fs::read(&input.path).await?;
        match (self, changes) {
            (Backend::Image, Some(changes)) => image::edit(&data, format, changes),
            (Backend::Image, None) => image::remove(&data, format),
        }
    }
}

struct Metadata {
    descriptor: OperationDescriptor,
}

impl Metadata {
    fn new() -> Self {
        Self {
            descriptor: OperationDescriptor {
                id: "meta.edit".into(),
                group: OperationGroup::Tools,
                label: "Metadata".into(),
                icon: "Tags".into(),
                options: fields(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            },
        }
    }
}

fn fields() -> Vec<OptionField> {
    let actions = [(VIEW, "View"), (EDIT, "Edit"), (REMOVE, "Remove all")];
    let mut fields = vec![select(ACTION, "Action", &actions, VIEW)];
    let text = |(key, label): (&str, &str)| {
        let empty = Some(OptionValue::Text(String::new()));
        shown_when(field(key, label, OptionKind::Text, empty), ACTION, EDIT)
    };
    fields.extend(changes::TEXT_FIELDS.into_iter().map(text));
    let gps = field(
        changes::REMOVE_GPS,
        "Remove GPS location",
        OptionKind::Toggle,
        Some(OptionValue::Bool(false)),
    );
    fields.push(shown_when(gps, ACTION, EDIT));
    fields
}

#[async_trait]
impl Operation for Metadata {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty()
            && files
                .iter()
                .all(|file| file.format.and_then(Backend::for_format).is_some())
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
        let action = options.text(ACTION).unwrap_or(VIEW);
        let changes = (action == EDIT)
            .then(|| Changes::new(options))
            .transpose()?;
        let mut output = JobOutput::default();
        for input in inputs {
            let format = input.format.ok_or(OpError::Unsupported)?;
            let backend = Backend::for_format(format).ok_or(OpError::Unsupported)?;
            if action == VIEW {
                let rows = backend.view(input, format).await?;
                output.table.get_or_insert_default().extend(rows);
                continue;
            }
            let bytes = backend.write(input, format, changes.as_ref()).await?;
            let suffix = if changes.is_some() {
                "tagged"
            } else {
                "stripped"
            };
            let planned = ctx
                .planner()
                .plan(&input.path, Naming::Suffixed { suffix, format })?;
            tokio::fs::write(planned.path(), &bytes).await?;
            output.files.push(ctx.planner().commit(planned)?);
        }
        if output.table.as_ref().is_some_and(Vec::is_empty) {
            output.table = None;
            output.text = Some(NO_METADATA.into());
        }
        Ok(output)
    }
}

fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: "metadata".into(),
        details: details.to_string(),
    }
}
