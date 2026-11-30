//! Video tools that work on the media editor's marks: trim, split and snapshot.
mod cut;
mod snapshot;
mod split;
mod trim;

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
}

/// A media editor tool: the editor's marks plus `options`.
fn descriptor(id: &str, label: &str, icon: &str, options: Vec<OptionField>) -> OperationDescriptor {
    let edit = OptionField {
        key: EDIT.into(),
        label: "Marks".into(),
        kind: OptionKind::Edit {
            editor: EditorKind::Media,
        },
        default: None,
        visible_if: None,
    };
    OperationDescriptor {
        id: id.into(),
        group: OperationGroup::Tools,
        label: label.into(),
        icon: icon.into(),
        options: [vec![edit], options].concat(),
        editor: Some(EditorKind::Media),
        requires: Vec::new(),
        platforms: Vec::new(),
    }
}

/// The media editor opens one file at a time.
fn is_one_video(files: &[FileInfo]) -> bool {
    matches!(files, [file] if file.family == Some(Family::Video))
}

/// A probed video and the marks the editor saved for it.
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
