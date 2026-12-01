use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::job::{Job, JobEvents, JobId, JobStatus};
use super::lock;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// One job's shared state; every change goes through it so the UI hears about it.
pub(super) struct Tracker {
    id: JobId,
    job: Mutex<Job>,
    /// Also held while emitting, so one job's events arrive in order.
    last_progress: Mutex<Option<Instant>>,
    events: Arc<dyn JobEvents>,
    cancel: CancellationToken,
    password: Mutex<Option<oneshot::Sender<String>>>,
    confirmation: Mutex<Option<oneshot::Sender<()>>>,
}

impl Tracker {
    pub(super) fn new(job: Job, events: Arc<dyn JobEvents>) -> Self {
        Self {
            id: job.id,
            job: Mutex::new(job),
            last_progress: Mutex::default(),
            events,
            cancel: CancellationToken::new(),
            password: Mutex::default(),
            confirmation: Mutex::default(),
        }
    }

    pub(super) fn id(&self) -> JobId {
        self.id
    }

    pub(super) fn snapshot(&self) -> Job {
        lock(&self.job).clone()
    }

    pub(super) fn cancel_token(&self) -> &CancellationToken {
        &self.cancel
    }

    /// Applies a change and emits it at once.
    pub(super) fn update(&self, change: impl FnOnce(&mut Job)) {
        let _order = lock(&self.last_progress);
        let job = {
            let mut job = lock(&self.job);
            change(&mut job);
            job.clone()
        };
        self.events.job_updated(&job);
    }

    /// Records progress but emits at most one progress event per interval.
    pub(super) fn progress(&self, fraction: f32, stage: Option<String>) {
        let mut last = lock(&self.last_progress);
        let mut job = lock(&self.job);
        if fraction.is_finite() {
            job.progress = fraction.clamp(0.0, 1.0);
        }
        job.stage = stage;
        let now = Instant::now();
        if last.is_some_and(|at| now.duration_since(at) < PROGRESS_INTERVAL) {
            return;
        }
        *last = Some(now);
        let snapshot = job.clone();
        drop(job);
        self.events.job_updated(&snapshot);
    }

    pub(super) fn wait_for_password(&self, prompt: String, answer: oneshot::Sender<String>) {
        *lock(&self.password) = Some(answer);
        self.update(|job| {
            job.status = JobStatus::WaitingForPassword;
            job.password_prompt = Some(prompt);
        });
    }

    pub(super) fn answer_password(&self, password: String) {
        if let Some(answer) = lock(&self.password).take() {
            let _ = answer.send(password);
        }
    }

    pub(super) fn wait_for_confirmation(&self, prompt: String, answer: oneshot::Sender<()>) {
        *lock(&self.confirmation) = Some(answer);
        self.update(|job| {
            job.status = JobStatus::WaitingForConfirmation;
            job.confirm_prompt = Some(prompt);
        });
    }

    pub(super) fn confirm(&self) {
        if let Some(answer) = lock(&self.confirmation).take() {
            let _ = answer.send(());
        }
    }
}
