use std::path::PathBuf;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::detect::FileInfo;
use crate::errors::OpError;
use crate::jobs::JobContext;

pub mod convert;
mod descriptor;
mod engines;
mod options;
mod pages;
mod registry;
mod validate;

pub use descriptor::{EditorKind, OperationDescriptor, OperationGroup, Platform};
pub use engines::{EngineAvailability, EngineId};
pub use options::{Choice, OptionField, OptionKind, OptionValue, OptionValues, VisibleIf};
pub use pages::PageRange;
pub use registry::{ListedOperation, Registry};
pub(crate) use validate::is_hex_color;

#[async_trait]
pub trait Operation: Send + Sync {
    fn descriptor(&self) -> &OperationDescriptor;
    /// The descriptor shown for `files`, for operations whose options or engines depend on the selection.
    fn descriptor_for(&self, _files: &[FileInfo]) -> OperationDescriptor {
        self.descriptor().clone()
    }
    fn accepts(&self, files: &[FileInfo]) -> bool;
    fn grouping(&self, files: &[FileInfo], options: &OptionValues) -> Grouping;
    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError>;
}

/// Whether a job runs once per input file or once for all inputs together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Grouping {
    PerFile,
    Combined,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JobOutput {
    pub files: Vec<PathBuf>,
    pub text: Option<String>,
    pub table: Option<Vec<(String, String)>>,
}
