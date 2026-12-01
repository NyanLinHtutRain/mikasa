use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use mikasa_core::catalog::{Family, Format};
use mikasa_core::detect::{FileInfo, inspect};
use mikasa_core::errors::{ErrorInfo, OpError};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window};

use super::{blocking, path_not_allowed, preview};
use crate::state::AppState;

const LABEL_PREFIX: &str = "float-";
const WIDTH: f64 = 176.0;
const HEIGHT: f64 = 200.0;
/// Each new window opens this far below and right of the last, wrapping after eight.
const CASCADE_STEP: f64 = 28.0;
const FILE_ICON: &[u8] = include_bytes!("../../icons/128x128.png");
const FILE_ICON_NAME: &str = "float-file.png";

/// The item each open Float window shows, by window label.
#[derive(Default)]
pub struct Floats {
    opened: AtomicU32,
    items: Mutex<HashMap<String, PathBuf>>,
}

impl Floats {
    fn add(&self, path: PathBuf) -> (String, u32) {
        let number = self.opened.fetch_add(1, Ordering::Relaxed);
        let label = format!("{LABEL_PREFIX}{number}");
        self.items().insert(label.clone(), path);
        (label, number)
    }

    fn get(&self, label: &str) -> Option<PathBuf> {
        self.items().get(label).cloned()
    }

    fn remove(&self, label: &str) {
        self.items().remove(label);
    }

    fn items(&self) -> std::sync::MutexGuard<'_, HashMap<String, PathBuf>> {
        self.items.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a Float window shows and drags.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FloatPreview {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    /// Thumbnail of an image or a PDF's first page, in the cache folder.
    pub image: Option<PathBuf>,
    /// PNG or JPEG shown under the pointer while dragging.
    pub drag_icon: PathBuf,
}

/// Opens one small always-on-top window per item.
pub fn open(app: &AppHandle, floats: &Floats, paths: &[PathBuf]) -> Result<(), ErrorInfo> {
    for path in paths {
        let (label, number) = floats.add(path.clone());
        let offset = CASCADE_STEP * f64::from(1 + number % 8);
        WebviewWindowBuilder::new(app, &label, WebviewUrl::App("float.html".into()))
            .title(display_name(path))
            .inner_size(WIDTH, HEIGHT)
            .position(offset, offset)
            .resizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .disable_drag_drop_handler()
            .build()
            .map_err(|error| {
                floats.remove(&label);
                ErrorInfo {
                    code: "floatFailed".into(),
                    message: "Mikasa could not open the Float window. Try again.".into(),
                    details: Some(error.to_string()),
                }
            })?;
    }
    Ok(())
}

/// Forgets a Float window's item once the window is gone.
pub fn forget(window: &Window) {
    if window.label().starts_with(LABEL_PREFIX)
        && let Some(state) = window.try_state::<AppState>()
    {
        state.floats.remove(window.label());
    }
}

/// The item the calling Float window shows, with its thumbnail.
#[tauri::command]
#[specta::specta]
pub async fn float_preview(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<FloatPreview, ErrorInfo> {
    let path = state
        .floats
        .get(window.label())
        .ok_or_else(path_not_allowed)?;
    let info = inspect(&path);
    let image = thumbnail(&app, &state, &info).await;
    let drag_icon = match &image {
        Some(image) => image.clone(),
        None => file_icon(&app).map_err(|error| ErrorInfo::from(&error))?,
    };
    Ok(FloatPreview {
        path,
        name: info.name,
        is_dir: info.is_dir,
        image,
        drag_icon,
    })
}

/// A thumbnail of an image or a PDF's first page; `None` for other items or when it fails.
async fn thumbnail(app: &AppHandle, state: &AppState, info: &FileInfo) -> Option<PathBuf> {
    let made = if info.format == Some(Format::Pdf) {
        preview::thumbnail(app, state, &info.path, 0)
            .await
            .map_err(|error| ErrorInfo::from(&error))
    } else if info.family == Some(Family::Image) {
        let path = info.path.clone();
        let dir = preview::preview_dir(app).map_err(|error| ErrorInfo::from(&error));
        blocking(move || {
            preview::write_image_preview(&path, &dir?, preview::THUMBNAIL_SIZE)
                .map(|preview| preview.path)
                .map_err(|error| ErrorInfo::from(&error))
        })
        .await
    } else {
        return None;
    };
    made.inspect_err(|error| log::warn!("could not make a Float thumbnail: {:?}", error.details))
        .ok()
}

/// The app icon, dragged for items that have no thumbnail.
fn file_icon(app: &AppHandle) -> Result<PathBuf, OpError> {
    let dir = preview::preview_dir(app)?;
    let target = dir.join(FILE_ICON_NAME);
    if !target.is_file() {
        fs::create_dir_all(&dir)?;
        fs::write(&target, FILE_ICON)?;
    }
    Ok(target)
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_gets_its_own_label_and_forgets_its_item_when_removed() {
        let floats = Floats::default();
        let (first, _) = floats.add(PathBuf::from("/a/photo.jpg"));
        let (second, number) = floats.add(PathBuf::from("/a/report.pdf"));
        assert_eq!(
            (first.as_str(), second.as_str(), number),
            ("float-0", "float-1", 1)
        );
        assert_eq!(floats.get(&second), Some(PathBuf::from("/a/report.pdf")));
        floats.remove(&first);
        assert_eq!(floats.get(&first), None);
        assert_eq!(floats.get("main"), None);
    }
}
