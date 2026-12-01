use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::errors::ErrorInfo;
use crate::operations::{JobOutput, OptionValues};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub struct JobId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum JobStatus {
    Queued,
    Running,
    WaitingForPassword,
    WaitingForConfirmation,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: JobId,
    pub operation_id: String,
    pub operation_label: String,
    /// Kept with the options so the job can be retried with another output folder.
    pub inputs: Vec<PathBuf>,
    pub options: OptionValues,
    pub status: JobStatus,
    /// From 0 to 1.
    pub progress: f32,
    pub stage: Option<String>,
    pub password_prompt: Option<String>,
    pub confirm_prompt: Option<String>,
    pub output: Option<JobOutput>,
    pub error: Option<ErrorInfo>,
}

impl Job {
    pub(super) fn queued(
        id: JobId,
        operation_id: String,
        operation_label: String,
        inputs: Vec<PathBuf>,
        options: OptionValues,
    ) -> Self {
        Self {
            id,
            operation_id,
            operation_label,
            inputs,
            options,
            status: JobStatus::Queued,
            progress: 0.0,
            stage: None,
            password_prompt: None,
            confirm_prompt: None,
            output: None,
            error: None,
        }
    }
}

/// Receives every job change; the app forwards them to the UI.
pub trait JobEvents: Send + Sync {
    fn job_updated(&self, job: &Job);
}
