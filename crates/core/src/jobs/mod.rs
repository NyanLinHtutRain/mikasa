use std::sync::{Mutex, MutexGuard, PoisonError};

mod context;
mod job;
mod progress;
mod runner;
#[cfg(test)]
mod tests;

pub use context::JobContext;
pub use job::{Job, JobEvents, JobId, JobStatus};
pub use runner::JobRunner;

/// A panicking job must not lock the others out of shared state.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
