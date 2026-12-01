use crate::events::UpdateAvailable;
use crate::state::AppState;
use mikasa_core::errors::ErrorInfo;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};
use tauri_specta::Event;
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const WAKE_EVERY: Duration = Duration::from_secs(60 * 60);
const LAST_CHECK_FILE: &str = "last-update-check";
/// The update found by the last check, kept until the user installs it.
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<Update>>);
impl PendingUpdate {
    fn get(&self) -> Option<Update> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
    fn set(&self, update: Update) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(update);
    }
}
#[tauri::command]
#[specta::specta]
pub fn pending_update(state: State<'_, AppState>) -> Option<UpdateAvailable> {
    state.pending_update.get().map(|update| UpdateAvailable {
        version: update.version,
    })
}
/// Downloads and installs the pending update, then restarts Mikasa.
#[tauri::command]
#[specta::specta]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Result<(), ErrorInfo> {
    let update = state.pending_update.get().ok_or_else(|| ErrorInfo {
        code: "noUpdate".into(),
        message: "There is no update to install. Mikasa checks again tomorrow.".into(),
        details: None,
    })?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| ErrorInfo {
            code: "updateFailed".into(),
            message:
                "Mikasa could not install the update. Check your internet connection and try again."
                    .into(),
            details: Some(error.to_string()),
        })?;
    app.restart()
}
/// Checks for updates now and then every hour, each time only if the setting allows it.
pub fn watch(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            check_if_due(&app).await;
            tokio::time::sleep(WAKE_EVERY).await;
        }
    });
}
async fn check_if_due(app: &AppHandle) {
    let state = app.state::<AppState>();
    let stamp = state.settings_dir.join(LAST_CHECK_FILE);
    let enabled = state.settings().update_check;
    let checked = when_due(enabled, &stamp, SystemTime::now(), || async {
        app.updater()?.check().await
    })
    .await;
    match checked {
        None | Some(Ok(None)) => {}
        Some(Ok(Some(update))) => {
            let available = UpdateAvailable {
                version: update.version.clone(),
            };
            log::info!("Mikasa {} is available", available.version);
            state.pending_update.set(update);
            if let Err(error) = available.emit(app) {
                log::warn!("could not announce the update: {error}");
            }
        }
        Some(Err(error)) => log::warn!("could not check for updates: {error}"),
    }
}
/// Runs `check` only when the setting is on and the last recorded check is a day old.
async fn when_due<T, F: Future<Output = T>>(
    enabled: bool,
    stamp: &Path,
    now: SystemTime,
    check: impl FnOnce() -> F,
) -> Option<T> {
    if !enabled || !is_due(last_check(stamp), now) {
        return None;
    }
    // Without a saved time the next wake would check again, so skip instead.
    if let Err(error) = save_check_time(stamp, now) {
        log::warn!("could not record the update check time: {error}");
        return None;
    }
    Some(check().await)
}
fn is_due(last: Option<SystemTime>, now: SystemTime) -> bool {
    last.is_none_or(
        |last| !matches!(now.duration_since(last), Ok(elapsed) if elapsed < CHECK_EVERY),
    )
}
fn last_check(stamp: &Path) -> Option<SystemTime> {
    let seconds = fs::read_to_string(stamp).ok()?.trim().parse().ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}
fn save_check_time(stamp: &Path, now: SystemTime) -> std::io::Result<()> {
    let seconds = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    if let Some(dir) = stamp.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(stamp, seconds.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    fn run(enabled: bool, stamp: &Path, now: SystemTime) -> bool {
        let requests = Cell::new(0);
        tauri::async_runtime::block_on(when_due(enabled, stamp, now, || async {
            requests.set(requests.get() + 1);
        }));
        requests.get() == 1
    }
    #[test]
    fn makes_no_request_with_the_setting_off() {
        let dir = tempfile::tempdir().unwrap();
        let stamp = dir.path().join(LAST_CHECK_FILE);
        assert!(!run(false, &stamp, SystemTime::now()));
        fs::write(&stamp, "0").unwrap();
        assert!(!run(false, &stamp, SystemTime::now()));
        assert_eq!(fs::read_to_string(&stamp).unwrap(), "0");
    }
    #[test]
    fn checks_at_most_once_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let stamp = dir.path().join("config").join(LAST_CHECK_FILE);
        let now = SystemTime::now();
        assert!(run(true, &stamp, now));
        assert!(!run(true, &stamp, now + Duration::from_secs(60 * 60)));
        assert!(!run(
            true,
            &stamp,
            now + CHECK_EVERY - Duration::from_secs(1)
        ));
        assert!(run(true, &stamp, now + CHECK_EVERY));
    }
    #[test]
    fn checks_again_after_the_clock_moves_back_or_the_record_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let stamp = dir.path().join(LAST_CHECK_FILE);
        let now = SystemTime::now();
        fs::write(&stamp, "not a time").unwrap();
        assert!(run(true, &stamp, now));
        assert!(run(true, &stamp, now - Duration::from_secs(60)));
    }
}
