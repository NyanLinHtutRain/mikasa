use std::path::PathBuf;

use mikasa_core::jobs::{Job, JobEvents, JobStatus};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::AppHandle;
use tauri_specta::Event;

#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "job:update")]
pub struct JobUpdate(pub Job);

/// Files another launch of Mikasa passed on the command line.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "files:opened")]
pub struct FilesOpened {
    pub paths: Vec<PathBuf>,
}

/// The notice Clean Paste shows after a run.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "clean:done")]
pub struct CleanDone {
    /// `false` when the clipboard had no text or cleaning failed; it is then unchanged.
    pub cleaned: bool,
    pub message: String,
}
/// A newer Mikasa release the user can choose to install.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "update:available")]
pub struct UpdateAvailable {
    pub version: String,
}
pub struct TauriJobEvents(pub AppHandle);

impl JobEvents for TauriJobEvents {
    fn job_updated(&self, job: &Job) {
        if job.status == JobStatus::Failed
            && let Some(error) = &job.error
        {
            log::warn!("Job {} failed: {}", job.id.0, error.code);
            log::debug!("Job {} details: {:?}", job.id.0, error.details);
        }
        if let Err(error) = JobUpdate(job.clone()).emit(&self.0) {
            log::error!("Could not send a job update to the window: {error}");
        }
    }
}
