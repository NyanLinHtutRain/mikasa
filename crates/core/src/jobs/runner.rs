use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::Semaphore;
use tokio::task::JoinError;

use crate::detect::FileInfo;
use crate::errors::{ErrorInfo, OpError};
use crate::operations::{Grouping, JobOutput, Operation, OptionValues, Registry};
use crate::output::{OutputLocation, OutputPlanner};
use crate::settings::Settings;
use crate::sidecar::Sidecars;

use super::context::JobContext;
use super::job::{Job, JobEvents, JobId, JobStatus};
use super::lock;
use super::progress::Tracker;

/// Runs operations as background jobs, a limited number at a time.
pub struct JobRunner {
    registry: Arc<Registry>,
    events: Arc<dyn JobEvents>,
    sidecars: Arc<Sidecars>,
    slots: Arc<Semaphore>,
    limit: AtomicUsize,
    jobs: Mutex<Vec<Arc<Tracker>>>,
    next_id: AtomicU32,
}

impl JobRunner {
    pub fn new(
        registry: Arc<Registry>,
        events: Arc<dyn JobEvents>,
        sidecars: Arc<Sidecars>,
        concurrency: usize,
    ) -> Self {
        let concurrency = concurrency.max(1);
        Self {
            registry,
            events,
            sidecars,
            slots: Arc::new(Semaphore::new(concurrency)),
            limit: AtomicUsize::new(concurrency),
            jobs: Mutex::default(),
            next_id: AtomicU32::new(1),
        }
    }

    /// Queues one job per file, or one job for operations that combine files.
    /// Must be called inside a Tokio runtime.
    pub fn start(
        &self,
        operation_id: &str,
        files: Vec<FileInfo>,
        options: OptionValues,
        settings: Arc<Settings>,
        output_folder: Option<PathBuf>,
    ) -> Result<Vec<JobId>, OpError> {
        let operation = self
            .registry
            .get(operation_id)
            .ok_or(OpError::Unsupported)?;
        self.start_with(operation, files, options, settings, output_folder)
    }
    /// Like `start`, for an operation that is not in the registry and so never appears in a file grid.
    /// Must be called inside a Tokio runtime.
    pub fn start_with(
        &self,
        operation: Arc<dyn Operation>,
        files: Vec<FileInfo>,
        options: OptionValues,
        settings: Arc<Settings>,
        output_folder: Option<PathBuf>,
    ) -> Result<Vec<JobId>, OpError> {
        if !operation.accepts(&files) {
            return Err(OpError::Unsupported);
        }
        let mut fields = operation.descriptor().options.clone();
        settings.apply_option_defaults(&mut fields);
        let options = options.validate(&fields)?;
        let location =
            output_folder.map_or_else(|| settings.output_location.clone(), OutputLocation::Folder);
        let planner = Arc::new(OutputPlanner::new(location));
        let batches = match operation.grouping(&files, &options) {
            Grouping::PerFile => files.into_iter().map(|file| vec![file]).collect(),
            Grouping::Combined => vec![files],
        };
        Ok(batches
            .into_iter()
            .map(|inputs| {
                let tracker = self.track(operation.as_ref(), &inputs, &options);
                let id = tracker.id();
                let ctx = JobContext::new(
                    tracker.clone(),
                    planner.clone(),
                    settings.clone(),
                    self.sidecars.clone(),
                );
                tokio::spawn(run(
                    tracker,
                    ctx,
                    self.slots.clone(),
                    operation.clone(),
                    inputs,
                    options.clone(),
                ));
                id
            })
            .collect())
    }

    /// Changes how many jobs run at once. Running jobs finish; jobs started later use the new limit.
    /// Must be called inside a Tokio runtime.
    pub fn set_concurrency(&self, concurrency: usize) {
        let concurrency = concurrency.max(1);
        let previous = self.limit.swap(concurrency, Ordering::SeqCst);
        if concurrency > previous {
            self.slots.add_permits(concurrency - previous);
        } else if concurrency < previous {
            let excess = previous - concurrency;
            let slots = self.slots.clone();
            tokio::spawn(async move {
                let excess = u32::try_from(excess).unwrap_or(u32::MAX);
                if let Ok(permits) = slots.acquire_many_owned(excess).await {
                    permits.forget();
                }
            });
        }
    }

    pub fn cancel(&self, id: JobId) {
        if let Some(tracker) = self.find(id) {
            tracker.cancel_token().cancel();
        }
    }

    pub fn answer_password(&self, id: JobId, password: String) {
        if let Some(tracker) = self.find(id) {
            tracker.answer_password(password);
        }
    }

    pub fn confirm(&self, id: JobId) {
        if let Some(tracker) = self.find(id) {
            tracker.confirm();
        }
    }

    pub fn list(&self) -> Vec<Job> {
        lock(&self.jobs).iter().map(|job| job.snapshot()).collect()
    }

    fn find(&self, id: JobId) -> Option<Arc<Tracker>> {
        lock(&self.jobs).iter().find(|job| job.id() == id).cloned()
    }

    fn track(
        &self,
        operation: &dyn Operation,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Arc<Tracker> {
        let descriptor = operation.descriptor();
        let job = Job::queued(
            JobId(self.next_id.fetch_add(1, Ordering::Relaxed)),
            descriptor.id.clone(),
            descriptor.label.clone(),
            inputs.iter().map(|file| file.path.clone()).collect(),
            options.clone(),
        );
        let tracker = Arc::new(Tracker::new(job, self.events.clone()));
        lock(&self.jobs).push(tracker.clone());
        tracker.update(|_| {});
        tracker
    }
}

async fn run(
    tracker: Arc<Tracker>,
    ctx: JobContext,
    slots: Arc<Semaphore>,
    operation: Arc<dyn Operation>,
    inputs: Vec<FileInfo>,
    options: OptionValues,
) {
    let cancel = tracker.cancel_token().clone();
    let permit = tokio::select! {
        biased;
        () = cancel.cancelled() => None,
        permit = slots.acquire_owned() => permit.ok(),
    };
    let Some(_permit) = permit else {
        return tracker.update(|job| settle(job, Err(OpError::Cancelled)));
    };
    tracker.update(|job| job.status = JobStatus::Running);
    let operation_id = operation.descriptor().id.clone();
    // Its own task, so a panic fails only this job and dropping the context removes partial outputs.
    let work = tokio::spawn(async move {
        tokio::select! {
            biased;
            () = ctx.cancel_token().cancelled() => Err(OpError::Cancelled),
            result = operation.run(&ctx, &inputs, &options) => result,
        }
    });
    let result = match work.await {
        Ok(Err(_)) if cancel.is_cancelled() => Err(OpError::Cancelled),
        Ok(result) => result,
        Err(error) => Err(OpError::EngineFailed {
            engine: operation_id,
            details: panic_message(error),
        }),
    };
    tracker.update(|job| settle(job, result));
}

fn settle(job: &mut Job, result: Result<JobOutput, OpError>) {
    job.stage = None;
    job.password_prompt = None;
    job.confirm_prompt = None;
    match result {
        Ok(output) => {
            job.status = JobStatus::Done;
            job.progress = 1.0;
            job.output = Some(output);
        }
        Err(OpError::Cancelled) => job.status = JobStatus::Cancelled,
        Err(error) => {
            job.status = JobStatus::Failed;
            job.error = Some(ErrorInfo::from(&error));
        }
    }
}

fn panic_message(error: JoinError) -> String {
    match error.try_into_panic() {
        Ok(payload) => payload
            .downcast_ref::<&str>()
            .map(|message| (*message).to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "The operation panicked.".into()),
        Err(error) => error.to_string(),
    }
}
