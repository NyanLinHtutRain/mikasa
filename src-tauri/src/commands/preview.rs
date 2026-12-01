use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use mikasa_core::catalog::{Family, Format};
use mikasa_core::detect::inspect;
use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::operations::Platform;
use mikasa_engines::ffmpeg::preview::{self, Proxy};
use mikasa_engines::ffmpeg::{self, probe};
use mikasa_engines::mupdf;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;

use super::{blocking, path_not_allowed};
use crate::state::AppState;

/// Folder inside the app cache that the asset protocol may serve.
const PREVIEW_DIR: &str = "previews";
pub(super) const THUMBNAIL_SIZE: u32 = 256;
const EDITOR_SIZE: u32 = 2048;

/// A preview copy in the cache folder; `width` and `height` are the full image's.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImagePreview {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
}

/// Writes a downscaled upright copy of a selected image, or of a video's middle frame, for the image editor.
#[tauri::command]
#[specta::specta]
pub async fn preview_image(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<ImagePreview, ErrorInfo> {
    if !state.session_paths.is_selected(&path) {
        return Err(path_not_allowed());
    }
    let dir = preview_dir(&app).map_err(|error| ErrorInfo::from(&error))?;
    let image = if inspect(&path).family == Some(Family::Video) {
        frame(&app, &state, &path)
            .await
            .map_err(|error| ErrorInfo::from(&error))?
    } else {
        path
    };
    blocking(move || {
        write_image_preview(&image, &dir, EDITOR_SIZE).map_err(|error| ErrorInfo::from(&error))
    })
    .await
}

/// What the media editor plays: the source when the webview can, otherwise a low-resolution copy.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MediaPreview {
    pub path: PathBuf,
    /// Seconds.
    pub duration: f64,
    pub video: bool,
}

#[tauri::command]
#[specta::specta]
pub async fn preview_media(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<MediaPreview, ErrorInfo> {
    if !state.session_paths.is_selected(&path) {
        return Err(path_not_allowed());
    }
    media(&app, &state, &path)
        .await
        .map_err(|error| ErrorInfo::from(&error))
}

/// Peak levels from 0 to 1 across the first audio stream, for the media editor's timeline.
#[tauri::command]
#[specta::specta]
pub async fn media_waveform(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<Vec<f32>, ErrorInfo> {
    if !state.session_paths.is_selected(&path) {
        return Err(path_not_allowed());
    }
    waveform(&app, &state, &path)
        .await
        .map_err(|error| ErrorInfo::from(&error))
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

pub(super) fn write_image_preview(
    path: &Path,
    dir: &Path,
    side: u32,
) -> Result<ImagePreview, OpError> {
    let format = inspect(path).format.ok_or(OpError::Unsupported)?;
    let preview = mikasa_engines::image_preview(path, format, side)?;
    let name = format!(
        "{:016x}-{side}.{}",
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

pub(super) async fn thumbnail(
    app: &AppHandle,
    state: &AppState,
    pdf: &Path,
    page: u32,
) -> Result<PathBuf, OpError> {
    let name = format!("pdf-{:016x}-{page}.png", file_key(pdf)?);
    cached(app, &name, async |temp| {
        let cancel = CancellationToken::new();
        mupdf::thumbnail(&state.sidecars, pdf, page, THUMBNAIL_SIZE, temp, &cancel).await
    })
    .await
}

async fn frame(app: &AppHandle, state: &AppState, video: &Path) -> Result<PathBuf, OpError> {
    let name = format!("frame-{:016x}.png", file_key(video)?);
    cached(app, &name, async |temp| {
        let cancel = CancellationToken::new();
        preview::write_frame(&state.sidecars, video, temp, &cancel).await
    })
    .await
}

async fn media(app: &AppHandle, state: &AppState, source: &Path) -> Result<MediaPreview, OpError> {
    let cancel = CancellationToken::new();
    let info = probe::probe(&state.sidecars, source, &cancel).await?;
    let format = inspect(source).format.ok_or(OpError::Unsupported)?;
    let duration = info.duration.ok_or(OpError::Unsupported)?;
    if info.video().is_none() && info.audio().is_none() {
        return Err(OpError::Unsupported);
    }
    let proxy = Proxy::for_platform(Platform::current());
    let path = if proxy.plays(format, &info) {
        let source = fs::canonicalize(source)?;
        app.asset_protocol_scope()
            .allow_file(&source)
            .map_err(|error| OpError::Io(std::io::Error::other(error)))?;
        source
    } else {
        let name = format!("media-{:016x}.{}", file_key(source)?, proxy.extension());
        cached(app, &name, async |temp| {
            let args = proxy.args(&info, source, temp);
            ffmpeg::run(&state.sidecars, &args, Some(duration), &cancel, |_| {}).await
        })
        .await?
    };
    Ok(MediaPreview {
        path,
        duration,
        video: info.video().is_some(),
    })
}

async fn waveform(app: &AppHandle, state: &AppState, source: &Path) -> Result<Vec<f32>, OpError> {
    let name = format!("wave-{:016x}.json", file_key(source)?);
    let path = cached(app, &name, async |temp| {
        let cancel = CancellationToken::new();
        preview::write_waveform(&state.sidecars, source, temp, &cancel).await
    })
    .await?;
    preview::read_waveform(&path)
}

/// Returns the preview file `name`, writing it with `write` unless an earlier call did.
async fn cached(
    app: &AppHandle,
    name: &str,
    write: impl AsyncFnOnce(&Path) -> Result<(), OpError>,
) -> Result<PathBuf, OpError> {
    let folder = preview_dir(app)?;
    let target = folder.join(name);
    if target.is_file() {
        return Ok(target);
    }
    fs::create_dir_all(&folder)?;
    let suffix = Path::new(name)
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    let temp = tempfile::Builder::new()
        .suffix(&suffix)
        .tempfile_in(&folder)?
        .into_temp_path();
    write(&temp).await?;
    temp.persist(&target).map_err(|error| error.error)?;
    Ok(target)
}

/// Empties the preview folder so copies from earlier sessions do not pile up.
pub fn clear_previews(app: &AppHandle) -> Result<(), OpError> {
    remove_folder(&preview_dir(app)?)
}

fn remove_folder(folder: &Path) -> Result<(), OpError> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

pub(super) fn preview_dir(app: &AppHandle) -> Result<PathBuf, OpError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_removes_every_preview_and_tolerates_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(PREVIEW_DIR);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("media-1.mp4"), b"proxy").unwrap();
        fs::write(folder.join("wave-1.json"), b"[0.5]").unwrap();
        remove_folder(&folder).unwrap();
        assert!(!folder.exists());
        remove_folder(&folder).unwrap();
    }
}
