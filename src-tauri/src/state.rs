use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use mikasa_core::jobs::JobRunner;
use mikasa_core::operations::{EngineAvailability, Registry};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use tauri::{AppHandle, Manager};

use crate::clipboard::SystemClipboard;
use crate::commands::float::Floats;
use crate::commands::update::PendingUpdate;
use crate::events::TauriJobEvents;
use crate::paths::SessionPaths;
use crate::platform::Native;

pub struct AppState {
    pub registry: Arc<Registry>,
    pub runner: JobRunner,
    settings: RwLock<Arc<Settings>>,
    pub settings_dir: PathBuf,
    pub engines: EngineAvailability,
    pub sidecars: Arc<Sidecars>,
    pub clipboard: SystemClipboard,
    pub session_paths: Arc<SessionPaths>,
    pub fonts: OnceLock<Vec<String>>,
    pub platform: Native,
    pub paste_guide_shown: AtomicBool,
    pub floats: Floats,
    pub pending_update: PendingUpdate,
    startup_files: Mutex<Vec<PathBuf>>,
}

impl AppState {
    pub fn new(app: &AppHandle) -> Result<Self, Box<dyn Error>> {
        let settings_dir = app.path().app_config_dir()?;
        let settings = Arc::new(Settings::load(&settings_dir));
        let exe = std::env::current_exe()?;
        let bin_dir = exe.parent().ok_or("the app has no folder")?;
        let soffice =
            mikasa_engines::libreoffice::find_soffice(settings.libre_office_path.as_deref());
        let sidecars = Sidecars::new(bin_dir.to_path_buf())
            .with_soffice(soffice)
            .with_pages(mikasa_engines::pages_installed());
        let sidecars = Arc::new(sidecars);
        let mut registry = Registry::default();
        mikasa_engines::register_all(&mut registry);
        let registry = Arc::new(registry);
        let runner = JobRunner::new(
            registry.clone(),
            Arc::new(TauriJobEvents(app.clone())),
            sidecars.clone(),
            settings.job_concurrency(),
        );
        Ok(Self {
            registry,
            runner,
            settings: RwLock::new(settings),
            settings_dir,
            engines: sidecars.availability(),
            sidecars,
            clipboard: SystemClipboard::default(),
            session_paths: Arc::default(),
            fonts: OnceLock::new(),
            platform: Native,
            paste_guide_shown: AtomicBool::new(false),
            floats: Floats::default(),
            pending_update: PendingUpdate::default(),
            startup_files: Mutex::default(),
        })
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn replace_settings(&self, settings: Settings) {
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(settings);
    }

    pub fn set_startup_files(&self, paths: Vec<PathBuf>) {
        *self
            .startup_files
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = paths;
    }

    pub fn take_startup_files(&self) -> Vec<PathBuf> {
        std::mem::take(
            &mut self
                .startup_files
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}
