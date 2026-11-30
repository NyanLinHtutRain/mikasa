use mikasa_core::detect::inspect;
use mikasa_core::jobs::{Job, JobEvents, JobRunner, JobStatus};
use mikasa_core::operations::{OptionValues, Registry};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

struct Finished(UnboundedSender<Job>);

impl JobEvents for Finished {
    fn job_updated(&self, job: &Job) {
        if matches!(
            job.status,
            JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled
        ) {
            let _ = self.0.send(job.clone());
        }
    }
}

/// Runs `operation` on all `inputs` at once with every engine registered and returns the finished jobs, in job order.
pub async fn run(
    sidecars: Sidecars,
    operation: &str,
    inputs: &[&Path],
    options: OptionValues,
    settings: Settings,
) -> Vec<Job> {
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let (sender, mut finished) = unbounded_channel();
    let runner = JobRunner::new(
        Arc::new(registry),
        Arc::new(Finished(sender)),
        Arc::new(sidecars),
        1,
    );
    let files = inputs.iter().map(|input| inspect(input)).collect();
    let ids = runner
        .start(operation, files, options, Arc::new(settings), None)
        .unwrap();
    let mut jobs = Vec::new();
    for _ in &ids {
        jobs.push(finished.recv().await.unwrap());
    }
    jobs.sort_by_key(|job| job.id.0);
    jobs
}
