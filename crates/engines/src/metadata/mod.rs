//! The Metadata tool: view, edit or remove metadata, dispatched to a backend by file family.
mod changes;
mod group;
mod image;
mod media;
mod pdf;
mod strip;
mod xmp;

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
use std::path::Path;
use std::sync::Arc;

const ACTION: &str = "action";
const VIEW: &str = "view";
const EDIT: &str = "edit";
const REMOVE: &str = "remove";
const REMOVE_CHAPTERS: &str = "removeChapters";
const REMOVE_COVER: &str = "removeCover";
const NO_METADATA: &str = "This file has no metadata.";

pub(crate) fn register(registry: &mut Registry) {
    registry.register(Arc::new(Metadata::new()));
}

/// The engine that reads and writes one family's metadata.
#[derive(Clone, Copy)]
enum Backend {
    Image,
    Media,
    Pdf,
}

/// What a metadata copy does besides keeping the media data.
#[derive(Clone, Copy)]
enum Rewrite<'a> {
    Edit(&'a Changes),
    Remove(Removal),
}

/// What Remove all drops besides the tags, for video and audio.
#[derive(Clone, Copy)]
struct Removal {
    chapters: bool,
    cover: bool,
}

impl Backend {
    fn for_format(format: Format) -> Option<Self> {
        match format.family() {
            Family::Image if image::FORMATS.contains(&format) => Some(Backend::Image),
            Family::Video | Family::Audio if media::supports(format) => Some(Backend::Media),
            _ if format == Format::Pdf => Some(Backend::Pdf),
            _ => None,
        }
    }

    /// Whether this backend uses the option field `key`.
    fn uses(self, key: &str) -> bool {
        match self {
            Backend::Pdf => key == ACTION || pdf::FIELDS.contains(&key),
            Backend::Image | Backend::Media => key != changes::KEYWORDS,
        }
    }

    async fn view(
        self,
        ctx: &JobContext,
        input: &FileInfo,
        format: Format,
    ) -> Result<Vec<(String, String)>, OpError> {
        match self {
            Backend::Image => Ok(image::view(&tokio::fs::read(&input.path).await?, format)),
            Backend::Media => media::view(ctx, &input.path, format).await,
            Backend::Pdf => pdf::view(ctx, &input.path).await,
        }
    }

    async fn write(
        self,
        ctx: &JobContext,
        input: &FileInfo,
        format: Format,
        rewrite: Rewrite<'_>,
        output: &Path,
    ) -> Result<(), OpError> {
        let path = &input.path;
        match (self, rewrite) {
            (Backend::Media, Rewrite::Edit(changes)) => {
                media::edit(ctx, path, format, changes, output).await
            }
            (Backend::Media, Rewrite::Remove(removal)) => {
                media::remove(ctx, path, format, removal, output).await
            }
            (Backend::Pdf, Rewrite::Edit(changes)) => pdf::edit(ctx, path, changes, output).await,
            (Backend::Pdf, Rewrite::Remove(_)) => pdf::remove(ctx, path, output).await,
            (Backend::Image, rewrite) => {
                let data = tokio::fs::read(path).await?;
                let bytes = match rewrite {
                    Rewrite::Edit(changes) => image::edit(&data, format, changes)?,
                    Rewrite::Remove(_) => image::remove(&data, format)?,
                };
                Ok(tokio::fs::write(output, bytes).await?)
            }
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
                description: String::new(),
                options: fields(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            }
            .described("View, edit or remove hidden file details."),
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
    let removals = [
        (REMOVE_CHAPTERS, "Remove chapters"),
        (REMOVE_COVER, "Remove cover art"),
    ];
    fields.extend(removals.into_iter().map(|(key, label)| {
        let on = Some(OptionValue::Bool(true));
        shown_when(field(key, label, OptionKind::Toggle, on), ACTION, REMOVE)
    }));
    fields
}

#[async_trait]
impl Operation for Metadata {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    /// Only the fields that every selected file's backend uses.
    fn descriptor_for(&self, files: &[FileInfo]) -> OperationDescriptor {
        let backends: Vec<Backend> = files
            .iter()
            .filter_map(|file| file.format.and_then(Backend::for_format))
            .collect();
        let mut descriptor = self.descriptor.clone();
        descriptor
            .options
            .retain(|field| backends.iter().all(|backend| backend.uses(&field.key)));
        descriptor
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
        let rewrite = match &changes {
            Some(changes) => Rewrite::Edit(changes),
            None => Rewrite::Remove(Removal {
                chapters: options.flag(REMOVE_CHAPTERS) != Some(false),
                cover: options.flag(REMOVE_COVER) != Some(false),
            }),
        };
        let mut output = JobOutput::default();
        for input in inputs {
            let format = input.format.ok_or(OpError::Unsupported)?;
            let backend = Backend::for_format(format).ok_or(OpError::Unsupported)?;
            if action == VIEW {
                let rows = backend.view(ctx, input, format).await?;
                output.table.get_or_insert_default().extend(rows);
                continue;
            }
            let suffix = if changes.is_some() {
                "tagged"
            } else {
                "stripped"
            };
            let planned = ctx
                .planner()
                .plan(&input.path, Naming::Suffixed { suffix, format })?;
            backend
                .write(ctx, input, format, rewrite, planned.path())
                .await?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(formats: &[Format]) -> Vec<String> {
        let files: Vec<FileInfo> = formats
            .iter()
            .map(|format| FileInfo {
                path: "file".into(),
                name: "file".into(),
                size: 1,
                format: Some(*format),
                family: Some(format.family()),
                is_dir: false,
                reason: None,
            })
            .collect();
        let descriptor = Metadata::new().descriptor_for(&files);
        descriptor
            .options
            .into_iter()
            .map(|field| field.key)
            .collect()
    }

    #[test]
    fn options_are_the_fields_every_selected_backend_uses() {
        let pdf = ["action", "title", "author", "description", "keywords"];
        assert_eq!(keys(&[Format::Pdf]), pdf);
        let photo = keys(&[Format::Jpg]);
        assert!(photo.contains(&"removeGps".to_string()));
        assert!(!photo.contains(&"keywords".to_string()));
        assert_eq!(keys(&[Format::Pdf, Format::Jpg]), pdf[..4]);
    }
}
