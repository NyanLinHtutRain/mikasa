//! Video and audio tools; most work on the media editor's marks.
mod audio;
mod compress;
mod cut;
mod join;
pub(super) mod snapshot;
mod speed;
mod split;
mod trim;
mod video;

use super::probe::{self, MediaInfo};
use mikasa_core::catalog::Family;
use mikasa_core::detect::FileInfo;
use mikasa_core::edit::MediaRanges;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    EditorKind, OperationDescriptor, OperationGroup, OptionField, OptionKind, OptionValues,
    Registry,
};
use std::sync::Arc;

const EDIT: &str = "edit";

pub(crate) fn register_tools(registry: &mut Registry) {
    registry.register(Arc::new(trim::Trim::new()));
    registry.register(Arc::new(split::Split::new()));
    registry.register(Arc::new(snapshot::Snapshot::new()));
    registry.register(Arc::new(join::Join::new()));
    video::register(registry);
    audio::register(registry);
    compress::register(registry);
}

/// A tool that runs with `options` and no editor.
fn plain(id: &str, label: &str, icon: &str, options: Vec<OptionField>) -> OperationDescriptor {
    OperationDescriptor {
        id: id.into(),
        group: OperationGroup::Tools,
        label: label.into(),
        icon: icon.into(),
        description: String::new(),
        options,
        editor: None,
        requires: Vec::new(),
        platforms: Vec::new(),
    }
}

/// A media editor tool: the editor's marks plus `options`.
fn descriptor(id: &str, label: &str, icon: &str, options: Vec<OptionField>) -> OperationDescriptor {
    edited(id, label, icon, EditorKind::Media, options)
}

/// A tool that opens `editor` and runs with its spec plus `options`.
fn edited(
    id: &str,
    label: &str,
    icon: &str,
    editor: EditorKind,
    options: Vec<OptionField>,
) -> OperationDescriptor {
    let edit = OptionField {
        key: EDIT.into(),
        label: match editor {
            EditorKind::Media => "Marks",
            _ => "Crop area",
        }
        .into(),
        kind: OptionKind::Edit { editor },
        default: None,
        visible_if: None,
    };
    OperationDescriptor {
        editor: Some(editor),
        ..plain(id, label, icon, [vec![edit], options].concat())
    }
}

/// The media editor opens one file at a time.
fn is_one_video(files: &[FileInfo]) -> bool {
    is_one(files, Family::Video)
}

fn are_videos(files: &[FileInfo]) -> bool {
    !files.is_empty() && files.iter().all(|file| file.family == Some(Family::Video))
}

fn is_one(files: &[FileInfo], family: Family) -> bool {
    matches!(files, [file] if file.family == Some(family))
}

/// A probed file and the marks the editor saved for it.
struct Marked {
    info: MediaInfo,
    duration: f64,
    marks: MediaRanges,
}

impl Marked {
    async fn read(
        ctx: &JobContext,
        input: &FileInfo,
        options: &OptionValues,
    ) -> Result<Self, OpError> {
        let info = probe::probe(ctx.sidecars(), &input.path, ctx.cancel_token()).await?;
        let duration = info
            .duration
            .filter(|seconds| *seconds > 0.0)
            .ok_or(OpError::Unsupported)?;
        let marks = MediaRanges::parse(options.get(EDIT), duration)?;
        Ok(Self {
            info,
            duration,
            marks,
        })
    }
}
