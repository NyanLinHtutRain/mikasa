use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::errors::{ErrorInfo, OpError};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};

use super::{blocking, path_not_allowed};
use crate::state::AppState;

/// Folder inside the app cache that the asset protocol may serve.
const PREVIEW_DIR: &str = "previews";

/// A preview copy in the cache folder; `width` and `height` are the full image's.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImagePreview {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
}

/// Writes a downscaled upright copy of a selected image for the image editor.
#[tauri::command]
#[specta::specta]
pub async fn preview_image(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<ImagePreview, ErrorInfo> {
    let session_paths = state.session_paths.clone();
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|error| io_error(std::io::Error::other(error)))?
        .join(PREVIEW_DIR);
    blocking(move || {
        if !session_paths.is_selected(&path) {
            return Err(path_not_allowed());
        }
        let format = inspect(&path)
            .format
            .ok_or_else(|| ErrorInfo::from(&OpError::Unsupported))?;
        let preview =
            mikasa_engines::image_preview(&path, format).map_err(|e| ErrorInfo::from(&e))?;
        let name = format!("{}.{}", cache_key(&path)?, format_extension(preview.format));
        let target = dir.join(name);
        fs::create_dir_all(&dir).map_err(io_error)?;
        fs::write(&target, &preview.bytes).map_err(io_error)?;
        Ok(ImagePreview {
            path: target,
            width: preview.width,
            height: preview.height,
        })
    })
    .await
}

/// Changes when the file is replaced, so the webview never shows a stale cached copy.
fn cache_key(path: &Path) -> Result<String, ErrorInfo> {
    let metadata = fs::metadata(path).map_err(io_error)?;
    let mut hasher = DefaultHasher::new();
    fs::canonicalize(path).map_err(io_error)?.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    metadata.modified().ok().hash(&mut hasher);
    Ok(format!("{:016x}", hasher.finish()))
}

fn format_extension(format: Format) -> &'static str {
    format.extensions().first().copied().unwrap_or("img")
}

fn io_error(error: std::io::Error) -> ErrorInfo {
    ErrorInfo::from(&OpError::Io(error))
}
