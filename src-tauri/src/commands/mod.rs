use mikasa_core::errors::ErrorInfo;
use tauri::async_runtime;

pub mod actions;
pub mod clean;
pub mod clean_docx;
pub mod files;
pub mod float;
pub mod jobs;
pub mod preview;
pub mod settings;
pub mod system;
pub mod update;

fn path_not_allowed() -> ErrorInfo {
    ErrorInfo {
        code: "pathNotAllowed".into(),
        message: "Mikasa can only use files you added. Add the file again and try again.".into(),
        details: None,
    }
}

/// Runs file system work off the command thread so commands return quickly.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ErrorInfo> + Send + 'static,
) -> Result<T, ErrorInfo> {
    async_runtime::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| {
            Err(ErrorInfo {
                code: "internal".into(),
                message: "Something went wrong inside Mikasa. Try again.".into(),
                details: Some(error.to_string()),
            })
        })
}
