use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_engines::mupdf;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;

use super::{blocking, path_not_allowed};
use crate::state::AppState;

/// Folder inside the app cache that the asset protocol may serve.
const PREVIEW_DIR: &str = "previews";
const THUMBNAIL_SIZE: u32 = 256;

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
    let dir = preview_dir(&app).map_err(|error| ErrorInfo::from(&error))?;
    blocking(move || {
        if !session_paths.is_selected(&path) {
            return Err(path_not_allowed());
        }
        write_image_preview(&path, &dir).map_err(|error| ErrorInfo::from(&error))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn pdf_page_count(state: State<'_, AppState>, path: PathBuf) -> Result<u32, ErrorInfo> {
    if !state.session_paths.is_selected(&path) {
        return Err(path_not_allowed());
    }
    let cancel = CancellationToken::new();
    mupdf::page_count(&state.sidecars, &path, &cancel)
        .await
        .map_err(|error| ErrorInfo::from(&error))
}

/// Renders a thumbnail of one PDF page into the cache folder; unchanged files reuse it.
#[tauri::command]
#[specta::specta]
pub async fn pdf_thumbnail(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    page: u32,
) -> Result<PathBuf, ErrorInfo> {
    if !state.session_paths.is_selected(&path) {
        return Err(path_not_allowed());
    }
    thumbnail(&app, &state, &path, page)
        .await
        .map_err(|error| ErrorInfo::from(&error))
}

fn write_image_preview(path: &Path, dir: &Path) -> Result<ImagePreview, OpError> {
    let format = inspect(path).format.ok_or(OpError::Unsupported)?;
    let preview = mikasa_engines::image_preview(path, format)?;
    let name = format!(
        "{:016x}.{}",
        file_key(path)?,
        format_extension(preview.format)
    );
    let target = dir.join(name);
    fs::create_dir_all(dir)?;
    fs::write(&target, &preview.bytes)?;
    Ok(ImagePreview {
        path: target,
        width: preview.width,
        height: preview.height,
    })
}

async fn thumbnail(
    app: &AppHandle,
    state: &AppState,
    pdf: &Path,
    page: u32,
) -> Result<PathBuf, OpError> {
    let folder = preview_dir(app)?;
    let thumbnail = folder.join(format!("pdf-{:016x}-{page}.png", file_key(pdf)?));
    if thumbnail.is_file() {
        return Ok(thumbnail);
    }
    fs::create_dir_all(&folder)?;
    let temp = tempfile::Builder::new()
        .suffix(".png")
        .tempfile_in(&folder)?
        .into_temp_path();
    let cancel = CancellationToken::new();
    mupdf::thumbnail(&state.sidecars, pdf, page, THUMBNAIL_SIZE, &temp, &cancel).await?;
    temp.persist(&thumbnail).map_err(|error| error.error)?;
    Ok(thumbnail)
}

fn preview_dir(app: &AppHandle) -> Result<PathBuf, OpError> {
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|error| OpError::Io(std::io::Error::other(error)))?
        .join(PREVIEW_DIR))
}

/// Changes when the file at `path` is replaced or edited, so no stale copy is shown.
fn file_key(path: &Path) -> Result<u64, OpError> {
    let metadata = fs::metadata(path)?;
    let mut hasher = DefaultHasher::new();
    fs::canonicalize(path)?.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    metadata.modified()?.hash(&mut hasher);
    Ok(hasher.finish())
}

fn format_extension(format: Format) -> &'static str {
    format.extensions().first().copied().unwrap_or("img")
}
