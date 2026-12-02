//! The image tools: resize, rotate and flip, compress, the editor tools and collage.
mod collage;
mod compress;
mod draw;
mod edit;
mod redact;
mod resize;
mod rotate;

use super::{RASTER, codec, exif, failed, pixels};
use async_trait::async_trait;
use image::{DynamicImage, Rgb};
use little_exif::metadata::Metadata;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    EditorKind, Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionField,
    OptionValues, Registry,
};
use mikasa_core::output::Naming;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

pub(crate) fn register(registry: &mut Registry) {
    for tool in [
        Tool::Resize,
        Tool::Rotate,
        Tool::Compress,
        Tool::Crop,
        Tool::Adjust,
        Tool::Annotate,
        Tool::Redact,
    ] {
        registry.register(Arc::new(ImageTool::new(tool)));
    }
    registry.register(Arc::new(collage::Collage::new()));
}

#[derive(Clone, Copy)]
enum Tool {
    Resize,
    Rotate,
    Compress,
    Crop,
    Adjust,
    Annotate,
    Redact,
}

impl Tool {
    fn descriptor(self) -> OperationDescriptor {
        let (id, label, icon, description, options): (_, _, _, _, Vec<OptionField>) = match self {
            Tool::Resize => (
                "image.resize",
                "Resize",
                "Scaling",
                "Change the size of a picture.",
                resize::fields(),
            ),
            Tool::Rotate => (
                "image.rotate",
                "Rotate and flip",
                "RotateCw",
                "Turn or mirror a picture.",
                rotate::fields(),
            ),
            Tool::Compress => (
                "image.compress",
                "Compress",
                "Shrink",
                "Make pictures smaller by quality or target size.",
                compress::fields(),
            ),
            Tool::Crop => (
                "image.crop",
                "Crop",
                "Crop",
                "Cut a picture down to the area you choose.",
                edit::fields(),
            ),
            Tool::Adjust => (
                "image.adjust",
                "Adjust",
                "SlidersHorizontal",
                "Change brightness, contrast and color.",
                edit::fields(),
            ),
            Tool::Annotate => (
                "image.annotate",
                "Annotate",
                "PenLine",
                "Draw, highlight and add text on a picture.",
                edit::fields(),
            ),
            Tool::Redact => (
                "image.redact",
                "Redact",
                "EyeOff",
                "Hide private parts of a picture.",
                edit::fields(),
            ),
        };
        OperationDescriptor {
            id: id.into(),
            group: OperationGroup::Tools,
            label: label.into(),
            icon: icon.into(),
            description: description.into(),
            options,
            editor: self.is_editor().then_some(EditorKind::Image),
            requires: Vec::new(),
            platforms: Vec::new(),
        }
    }
    fn is_editor(self) -> bool {
        matches!(
            self,
            Tool::Crop | Tool::Adjust | Tool::Annotate | Tool::Redact
        )
    }
}

/// A decoded input with what its output keeps from the original file.
pub(super) struct Source {
    pub image: DynamicImage,
    pub format: Format,
    pub metadata: Option<Metadata>,
    pub name: String,
    pub size: u64,
}

/// An encoded output, with a note for the user when it missed what they asked for.
pub(super) struct Edited {
    pub bytes: Vec<u8>,
    pub format: Format,
    pub suffix: &'static str,
    pub note: Option<String>,
}

struct ImageTool {
    tool: Tool,
    descriptor: OperationDescriptor,
}

impl ImageTool {
    fn new(tool: Tool) -> Self {
        Self {
            tool,
            descriptor: tool.descriptor(),
        }
    }

    async fn edit(
        &self,
        ctx: &JobContext,
        input: &FileInfo,
        options: &OptionValues,
    ) -> Result<Edited, OpError> {
        let format = input
            .format
            .filter(|format| RASTER.contains(format))
            .ok_or(OpError::Unsupported)?;
        let source = load(ctx, input, format).await?;
        match self.tool {
            Tool::Resize => {
                let resize = resize::Resize::new(options);
                transform(ctx, source, "resized", move |image| resize.apply(image)).await
            }
            Tool::Rotate => {
                let turn = rotate::Turn::new(options);
                transform(ctx, source, turn.suffix(), move |image| {
                    Ok(turn.apply(image))
                })
                .await
            }
            Tool::Compress => compress::run(ctx, source, options).await,
            Tool::Crop | Tool::Adjust | Tool::Annotate | Tool::Redact => {
                edit::run(ctx, source, options).await
            }
        }
    }
}

#[async_trait]
impl Operation for ImageTool {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        let count_fits = if self.tool.is_editor() {
            files.len() == 1
        } else {
            !files.is_empty()
        };
        count_fits
            && files
                .iter()
                .all(|file| file.format.is_some_and(|format| RASTER.contains(&format)))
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
        let mut output = JobOutput::default();
        let mut notes = Vec::new();
        for input in inputs {
            let edited = self.edit(ctx, input, options).await?;
            let naming = Naming::Suffixed {
                suffix: edited.suffix,
                format: edited.format,
            };
            let planned = ctx.planner().plan(&input.path, naming)?;
            tokio::fs::write(planned.path(), &edited.bytes).await?;
            output.files.push(ctx.planner().commit(planned)?);
            notes.extend(edited.note);
        }
        output.text = (!notes.is_empty()).then(|| notes.join("\n"));
        Ok(output)
    }
}

/// Runs `work` on the blocking pool; a cancelled job stops waiting for it.
pub(crate) async fn blocking<T: Send + 'static>(
    ctx: &JobContext,
    work: impl FnOnce() -> Result<T, OpError> + Send + 'static,
) -> Result<T, OpError> {
    let task = tokio::task::spawn_blocking(work);
    tokio::select! {
        biased;
        () = ctx.cancel_token().cancelled() => Err(OpError::Cancelled),
        result = task => result.map_err(failed)?,
    }
}

async fn load(ctx: &JobContext, input: &FileInfo, format: Format) -> Result<Source, OpError> {
    let path: PathBuf = input.path.clone();
    let name = input.name.clone();
    let keep_metadata = ctx.settings().keep_metadata;
    blocking(ctx, move || {
        let data = fs::read(&path)?;
        let image = super::decode(&data, &path, format, None)?;
        let metadata = keep_metadata.then(|| exif::read(&data, format)).flatten();
        Ok(Source {
            image,
            format,
            metadata,
            name,
            size: data.len() as u64,
        })
    })
    .await
}

/// Changes the pixels with `change` and encodes them in the source's format.
async fn transform(
    ctx: &JobContext,
    source: Source,
    suffix: &'static str,
    change: impl FnOnce(&DynamicImage) -> Result<DynamicImage, OpError> + Send + 'static,
) -> Result<Edited, OpError> {
    let format = source.format;
    let quality = ctx.settings().image_quality;
    let bytes = blocking(ctx, move || {
        let image = change(&source.image)?;
        encode(image, format, quality, source.metadata.as_ref())
    })
    .await?;
    Ok(Edited {
        bytes,
        format,
        suffix,
        note: None,
    })
}

/// Encodes `image` as `to`, laying transparent pixels on white when `to` cannot keep them.
pub(super) fn encode(
    image: DynamicImage,
    to: Format,
    quality: u8,
    metadata: Option<&Metadata>,
) -> Result<Vec<u8>, OpError> {
    let background = (!pixels::has_alpha(to)).then_some(Rgb([255, 255, 255]));
    codec::encode(
        &pixels::prepare(image, to, background),
        to,
        quality,
        metadata,
    )
}
