use std::sync::Arc;

use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::output::OutputPlanner;
use crate::settings::Settings;
use crate::sidecar::Sidecars;

use super::job::JobStatus;
use super::progress::Tracker;

/// What a running operation can use and report through.
pub struct JobContext {
    tracker: Arc<Tracker>,
    planner: Arc<OutputPlanner>,
    settings: Arc<Settings>,
    sidecars: Arc<Sidecars>,
}

impl JobContext {
    pub(super) fn new(
        tracker: Arc<Tracker>,
        planner: Arc<OutputPlanner>,
        settings: Arc<Settings>,
        sidecars: Arc<Sidecars>,
    ) -> Self {
        Self {
            tracker,
            planner,
            settings,
            sidecars,
        }
    }

    pub fn cancel_token(&self) -> &CancellationToken {
        self.tracker.cancel_token()
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_token().is_cancelled()
    }

    pub fn planner(&self) -> &OutputPlanner {
        &self.planner
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn sidecars(&self) -> &Sidecars {
        &self.sidecars
    }

    /// Reports how far the job is, from 0 to 1, and what it is doing now.
    pub fn progress(&self, fraction: f32, stage: Option<String>) {
        self.tracker.progress(fraction, stage);
    }

    /// Pauses the job until the user enters a password; `None` if the job is cancelled instead.
    pub async fn ask_password(&self, prompt: impl Into<String>) -> Option<String> {
        let (answer, receiver) = oneshot::channel();
        self.tracker.wait_for_password(prompt.into(), answer);
        let password = tokio::select! {
            biased;
            () = self.cancel_token().cancelled() => None,
            password = receiver => password.ok(),
        };
        if password.is_some() {
            self.tracker.update(|job| {
                job.status = JobStatus::Running;
                job.password_prompt = None;
            });
        }
        password
    }

    /// Pauses the job until the user chooses to continue; `false` if the job is cancelled instead.
    pub async fn ask_to_continue(&self, prompt: impl Into<String>) -> bool {
        let (answer, receiver) = oneshot::channel();
        self.tracker.wait_for_confirmation(prompt.into(), answer);
        let confirmed = tokio::select! {
            biased;
            () = self.cancel_token().cancelled() => false,
            answer = receiver => answer.is_ok(),
        };
        if confirmed {
            self.tracker.update(|job| {
                job.status = JobStatus::Running;
                job.confirm_prompt = None;
            });
        }
        confirmed
    }

    #[cfg(test)]
    pub fn for_test(output_folder: &std::path::Path) -> Self {
        use super::job::{Job, JobEvents, JobId};
        use crate::operations::OptionValues;
        use crate::output::OutputLocation;

        struct Ignore;
        impl JobEvents for Ignore {
            fn job_updated(&self, _job: &Job) {}
        }

        let job = Job::queued(
            JobId(0),
            String::new(),
            String::new(),
            Vec::new(),
            OptionValues::default(),
        );
        Self::new(
            Arc::new(Tracker::new(job, Arc::new(Ignore))),
            Arc::new(OutputPlanner::new(OutputLocation::Folder(
                output_folder.to_path_buf(),
            ))),
            Arc::new(Settings::default()),
            Arc::new(Sidecars::new(output_folder.to_path_buf())),
        )
    }
}
