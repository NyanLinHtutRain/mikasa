use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tokio::time::sleep;

use crate::catalog::Format;
use crate::detect::FileInfo;
use crate::errors::OpError;
use crate::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionValue, OptionValues,
    Registry,
};
use crate::output::Naming;
use crate::settings::Settings;
use crate::sidecar::Sidecars;

use super::{Job, JobContext, JobEvents, JobId, JobRunner, JobStatus};

#[derive(Clone, Copy)]
enum Behavior {
    /// Sleeps 10 ms while counting how many runs overlap.
    Sleep,
    FailOnBad,
    PanicOnBad,
    /// Writes a partial output, then waits until cancelled.
    Hang,
    AskPassword,
    AskToContinue,
    /// Reports progress 1000 times over one second.
    Progress,
}

struct Fake {
    descriptor: OperationDescriptor,
    behavior: Behavior,
    grouping: Grouping,
    runs: AtomicUsize,
    running: AtomicUsize,
    peak: AtomicUsize,
    partial: Mutex<Option<PathBuf>>,
}

#[async_trait]
impl Operation for Fake {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty()
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        self.grouping
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        _options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let bad = inputs.iter().any(|file| file.name == "bad");
        match self.behavior {
            Behavior::Sleep => {
                let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
                self.peak.fetch_max(now, Ordering::SeqCst);
                sleep(Duration::from_millis(10)).await;
                self.running.fetch_sub(1, Ordering::SeqCst);
            }
            Behavior::FailOnBad if bad => {
                return Err(OpError::EngineFailed {
                    engine: "fake".into(),
                    details: "broken".into(),
                });
            }
            Behavior::PanicOnBad if bad => panic!("boom"),
            Behavior::FailOnBad | Behavior::PanicOnBad => {}
            Behavior::Hang => {
                let planned = ctx
                    .planner()
                    .plan(&inputs[0].path, Naming::Converted(Format::Pdf))?;
                std::fs::write(planned.path(), b"partial")?;
                *self.partial.lock().unwrap() = Some(planned.path().to_path_buf());
                return std::future::pending().await;
            }
            Behavior::AskPassword => {
                let password = ctx
                    .ask_password("Enter the password")
                    .await
                    .ok_or(OpError::Cancelled)?;
                return Ok(JobOutput {
                    text: Some(password),
                    ..JobOutput::default()
                });
            }
            Behavior::AskToContinue => {
                if !ctx.ask_to_continue("Keep going?").await {
                    return Err(OpError::Cancelled);
                }
            }
            Behavior::Progress => {
                for step in 1..=1000 {
                    ctx.progress(step as f32 / 1000.0, None);
                    sleep(Duration::from_millis(1)).await;
                }
            }
        }
        Ok(JobOutput::default())
    }
}

#[derive(Default)]
struct Recorder(Mutex<Vec<Job>>);

impl JobEvents for Recorder {
    fn job_updated(&self, job: &Job) {
        self.0.lock().unwrap().push(job.clone());
    }
}

impl Recorder {
    fn events_for(&self, id: JobId) -> Vec<Job> {
        let events = self.0.lock().unwrap();
        events.iter().filter(|job| job.id == id).cloned().collect()
    }
}

struct Setup {
    runner: JobRunner,
    fake: Arc<Fake>,
    events: Arc<Recorder>,
    dir: tempfile::TempDir,
}

impl Setup {
    fn new(behavior: Behavior, grouping: Grouping, concurrency: usize) -> Self {
        let fake = Arc::new(Fake {
            descriptor: OperationDescriptor {
                id: "fake".into(),
                group: OperationGroup::Tools,
                label: "Fake".into(),
                icon: "Wrench".into(),
                description: String::new(),
                options: Vec::new(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            },
            behavior,
            grouping,
            runs: AtomicUsize::new(0),
            running: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            partial: Mutex::default(),
        });
        let mut registry = Registry::default();
        registry.register(fake.clone());
        let events = Arc::new(Recorder::default());
        let dir = tempfile::tempdir().unwrap();
        let sidecars = Arc::new(Sidecars::new(dir.path().to_path_buf()));
        let runner = JobRunner::new(Arc::new(registry), events.clone(), sidecars, concurrency);
        Self {
            runner,
            fake,
            events,
            dir,
        }
    }

    fn start(&self, names: &[&str]) -> Vec<JobId> {
        let files = names
            .iter()
            .map(|name| file(self.dir.path(), name))
            .collect();
        self.runner
            .start(
                "fake",
                files,
                OptionValues::default(),
                Arc::new(Settings::default()),
                None,
            )
            .unwrap()
    }

    fn job(&self, id: JobId) -> Job {
        self.runner
            .list()
            .into_iter()
            .find(|job| job.id == id)
            .unwrap()
    }

    async fn wait_for(&self, id: JobId, status: JobStatus) -> Job {
        eventually(|| self.job(id).status == status).await;
        self.job(id)
    }
}

fn file(dir: &Path, name: &str) -> FileInfo {
    FileInfo {
        path: dir.join(name),
        name: name.into(),
        size: 0,
        format: None,
        family: None,
        is_dir: false,
        reason: None,
    }
}

async fn eventually(check: impl Fn() -> bool) {
    for _ in 0..10_000 {
        if check() {
            return;
        }
        sleep(Duration::from_millis(1)).await;
    }
    panic!("condition never became true");
}

#[tokio::test(start_paused = true)]
async fn per_file_operations_get_one_job_per_file() {
    let setup = Setup::new(Behavior::Sleep, Grouping::PerFile, 4);
    let ids = setup.start(&["a", "b", "c"]);
    assert_eq!(ids.len(), 3);
    for id in ids {
        let job = setup.wait_for(id, JobStatus::Done).await;
        assert_eq!(job.inputs.len(), 1);
        assert_eq!(job.operation_label, "Fake");
        assert_eq!(job.progress, 1.0);
    }
}

#[tokio::test(start_paused = true)]
async fn combined_operations_get_one_job() {
    let setup = Setup::new(Behavior::Sleep, Grouping::Combined, 4);
    let ids = setup.start(&["a", "b", "c"]);
    assert_eq!(ids.len(), 1);
    let job = setup.wait_for(ids[0], JobStatus::Done).await;
    assert_eq!(job.inputs.len(), 3);
    assert_eq!(setup.fake.runs.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn start_rejects_unknown_operations_files_and_options() {
    let setup = Setup::new(Behavior::Sleep, Grouping::PerFile, 1);
    let settings = Arc::new(Settings::default());
    let files = vec![file(setup.dir.path(), "a")];
    let unknown = setup.runner.start(
        "missing",
        files.clone(),
        OptionValues::default(),
        settings.clone(),
        None,
    );
    assert!(matches!(unknown, Err(OpError::Unsupported)));
    let empty = setup.runner.start(
        "fake",
        Vec::new(),
        OptionValues::default(),
        settings.clone(),
        None,
    );
    assert!(matches!(empty, Err(OpError::Unsupported)));
    let mut options = OptionValues::default();
    options.insert("quality", OptionValue::Number(1.0));
    let invalid = setup.runner.start("fake", files, options, settings, None);
    assert!(matches!(invalid, Err(OpError::InvalidOptions(_))));
    assert!(setup.runner.list().is_empty());
}

#[tokio::test(start_paused = true)]
async fn concurrency_limit_is_respected() {
    let setup = Setup::new(Behavior::Sleep, Grouping::PerFile, 2);
    let ids = setup.start(&["a", "b", "c", "d", "e", "f"]);
    for id in ids {
        setup.wait_for(id, JobStatus::Done).await;
    }
    assert_eq!(setup.fake.peak.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn cancel_while_queued_never_runs_the_job() {
    let setup = Setup::new(Behavior::Hang, Grouping::PerFile, 1);
    let ids = setup.start(&["a", "b"]);
    eventually(|| setup.fake.partial.lock().unwrap().is_some()).await;
    assert_eq!(setup.job(ids[1]).status, JobStatus::Queued);
    setup.runner.cancel(ids[1]);
    setup.wait_for(ids[1], JobStatus::Cancelled).await;
    setup.runner.cancel(ids[0]);
    setup.wait_for(ids[0], JobStatus::Cancelled).await;
    assert_eq!(setup.fake.runs.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn cancel_mid_run_removes_partial_output() {
    let setup = Setup::new(Behavior::Hang, Grouping::PerFile, 1);
    let ids = setup.start(&["a"]);
    eventually(|| setup.fake.partial.lock().unwrap().is_some()).await;
    let partial = setup.fake.partial.lock().unwrap().clone().unwrap();
    assert!(partial.exists());
    setup.runner.cancel(ids[0]);
    let job = setup.wait_for(ids[0], JobStatus::Cancelled).await;
    assert!(job.error.is_none());
    assert!(!partial.exists());
    assert_eq!(std::fs::read_dir(setup.dir.path()).unwrap().count(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_failing_job_fails_alone() {
    let setup = Setup::new(Behavior::FailOnBad, Grouping::PerFile, 1);
    let ids = setup.start(&["a", "bad", "c"]);
    setup.wait_for(ids[0], JobStatus::Done).await;
    let failed = setup.wait_for(ids[1], JobStatus::Failed).await;
    setup.wait_for(ids[2], JobStatus::Done).await;
    let error = failed.error.unwrap();
    assert_eq!(error.code, "engineFailed");
    assert_eq!(error.details.as_deref(), Some("fake: broken"));
}

#[tokio::test(start_paused = true)]
async fn a_panicking_job_fails_alone() {
    let setup = Setup::new(Behavior::PanicOnBad, Grouping::PerFile, 1);
    let ids = setup.start(&["a", "bad", "c"]);
    setup.wait_for(ids[0], JobStatus::Done).await;
    let failed = setup.wait_for(ids[1], JobStatus::Failed).await;
    setup.wait_for(ids[2], JobStatus::Done).await;
    let error = failed.error.unwrap();
    assert_eq!(error.code, "engineFailed");
    assert_eq!(error.details.as_deref(), Some("fake: boom"));
}

#[tokio::test(start_paused = true)]
async fn answered_password_reaches_the_operation() {
    let setup = Setup::new(Behavior::AskPassword, Grouping::PerFile, 1);
    let ids = setup.start(&["a"]);
    let waiting = setup.wait_for(ids[0], JobStatus::WaitingForPassword).await;
    assert_eq!(
        waiting.password_prompt.as_deref(),
        Some("Enter the password")
    );
    setup.runner.answer_password(ids[0], "secret".into());
    let done = setup.wait_for(ids[0], JobStatus::Done).await;
    assert_eq!(done.output.unwrap().text.as_deref(), Some("secret"));
    assert!(done.password_prompt.is_none());
}

#[tokio::test(start_paused = true)]
async fn cancel_while_waiting_for_password() {
    let setup = Setup::new(Behavior::AskPassword, Grouping::PerFile, 1);
    let ids = setup.start(&["a"]);
    setup.wait_for(ids[0], JobStatus::WaitingForPassword).await;
    setup.runner.cancel(ids[0]);
    let job = setup.wait_for(ids[0], JobStatus::Cancelled).await;
    assert!(job.password_prompt.is_none());
    assert!(job.output.is_none());
}

#[tokio::test(start_paused = true)]
async fn confirmed_job_continues_and_cancelled_one_stops() {
    let setup = Setup::new(Behavior::AskToContinue, Grouping::PerFile, 2);
    let ids = setup.start(&["a", "b"]);
    let waiting = setup
        .wait_for(ids[0], JobStatus::WaitingForConfirmation)
        .await;
    assert_eq!(waiting.confirm_prompt.as_deref(), Some("Keep going?"));
    setup.runner.confirm(ids[0]);
    let done = setup.wait_for(ids[0], JobStatus::Done).await;
    assert!(done.confirm_prompt.is_none());
    setup
        .wait_for(ids[1], JobStatus::WaitingForConfirmation)
        .await;
    setup.runner.cancel(ids[1]);
    let cancelled = setup.wait_for(ids[1], JobStatus::Cancelled).await;
    assert!(cancelled.confirm_prompt.is_none());
}

#[tokio::test(start_paused = true)]
async fn progress_events_are_throttled() {
    let setup = Setup::new(Behavior::Progress, Grouping::PerFile, 1);
    let ids = setup.start(&["a"]);
    setup.wait_for(ids[0], JobStatus::Done).await;
    let events = setup.events.events_for(ids[0]);
    let running = events
        .iter()
        .filter(|job| job.status == JobStatus::Running)
        .count();
    let progress_events = running - 1;
    assert!(
        (10..=11).contains(&progress_events),
        "{progress_events} progress events"
    );
    assert_eq!(events[0].status, JobStatus::Queued);
    let last = events.last().unwrap();
    assert_eq!(last.status, JobStatus::Done);
    assert_eq!(last.progress, 1.0);
}
#[tokio::test(start_paused = true)]
async fn raising_concurrency_starts_queued_jobs() {
    let setup = Setup::new(Behavior::Hang, Grouping::PerFile, 1);
    let ids = setup.start(&["a", "b"]);
    setup.wait_for(ids[0], JobStatus::Running).await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(setup.job(ids[1]).status, JobStatus::Queued);
    setup.runner.set_concurrency(2);
    setup.wait_for(ids[1], JobStatus::Running).await;
}
#[tokio::test(start_paused = true)]
async fn lowering_concurrency_lets_running_jobs_finish_and_limits_later_ones() {
    let setup = Setup::new(Behavior::Hang, Grouping::PerFile, 2);
    let running = setup.start(&["a", "b"]);
    for &id in &running {
        setup.wait_for(id, JobStatus::Running).await;
    }
    setup.runner.set_concurrency(1);
    let queued = setup.start(&["c", "d"]);
    setup.runner.cancel(running[0]);
    setup.wait_for(running[0], JobStatus::Cancelled).await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(setup.job(running[1]).status, JobStatus::Running);
    assert_eq!(setup.job(queued[0]).status, JobStatus::Queued);
    setup.runner.cancel(running[1]);
    setup.wait_for(queued[0], JobStatus::Running).await;
    sleep(Duration::from_millis(50)).await;
    assert_eq!(setup.job(queued[1]).status, JobStatus::Queued);
}
#[tokio::test(start_paused = true)]
async fn start_with_runs_an_operation_that_is_not_in_the_registry() {
    let setup = Setup::new(Behavior::Sleep, Grouping::PerFile, 1);
    let hidden = Arc::new(Fake {
        descriptor: OperationDescriptor {
            id: "hidden".into(),
            label: "Hidden".into(),
            ..setup.fake.descriptor.clone()
        },
        behavior: Behavior::Sleep,
        grouping: Grouping::PerFile,
        runs: AtomicUsize::new(0),
        running: AtomicUsize::new(0),
        peak: AtomicUsize::new(0),
        partial: Mutex::default(),
    });
    let files = vec![file(setup.dir.path(), "a")];
    let rejected = setup.runner.start(
        "hidden",
        files.clone(),
        OptionValues::default(),
        Arc::new(Settings::default()),
        None,
    );
    assert!(matches!(rejected, Err(OpError::Unsupported)));
    let ids = setup
        .runner
        .start_with(
            hidden.clone(),
            files,
            OptionValues::default(),
            Arc::new(Settings::default()),
            None,
        )
        .unwrap();
    let job = setup.wait_for(ids[0], JobStatus::Done).await;
    assert_eq!(job.operation_label, "Hidden");
    assert_eq!(hidden.runs.load(Ordering::SeqCst), 1);
    assert_eq!(setup.runner.list().len(), 1);
}
