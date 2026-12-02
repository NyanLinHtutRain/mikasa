use serde::{Deserialize, Serialize};
use specta::Type;

use super::engines::EngineId;
use super::options::OptionField;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OperationDescriptor {
    pub id: String,
    pub group: OperationGroup,
    pub label: String,
    /// Name of the lucide-react icon shown with the operation.
    pub icon: String,
    /// One line shown under the label on tool cards; empty for conversions.
    pub description: String,
    pub options: Vec<OptionField>,
    pub editor: Option<EditorKind>,
    pub requires: Vec<EngineId>,
    /// Platforms the operation runs on; empty means all of them.
    pub platforms: Vec<Platform>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum OperationGroup {
    Convert,
    Tools,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum EditorKind {
    Image,
    Media,
    Pages,
    /// The image editor's crop tab alone, on a video frame.
    Crop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    Macos,
    Windows,
    Linux,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::Macos
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

impl OperationDescriptor {
    pub fn described(self, description: &str) -> Self {
        Self {
            description: description.into(),
            ..self
        }
    }
}
