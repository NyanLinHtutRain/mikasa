use mikasa_core::errors::ErrorInfo;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
/// Moves each item into `folder` and returns the new paths in order. Checks every item first, so a
/// taken name or a folder moved into itself moves nothing; existing files are never replaced.
pub fn move_into(paths: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, ErrorInfo> {
    let folder = fs::canonicalize(folder).map_err(|error| failed(folder, error))?;
    let mut names = HashSet::new();
    let mut moves = Vec::with_capacity(paths.len());
    for path in paths {
        let source = fs::canonicalize(path).map_err(|error| failed(path, error))?;
        let name = source
            .file_name()
            .ok_or_else(|| failed(path, ErrorKind::InvalidInput.into()))?;
        let target = folder.join(name);
        if source.parent() != Some(folder.as_path()) {
            if folder.starts_with(&source) {
                return Err(into_itself(name));
            }
            if !names.insert(name.to_ascii_lowercase()) || target.symlink_metadata().is_ok() {
                return Err(name_taken(name));
            }
        }
        moves.push((source, target));
    }
    for (source, target) in &moves {
        if source != target {
            move_item(source, target).map_err(|error| failed(source, error))?;
        }
    }
    Ok(moves.into_iter().map(|(_, target)| target).collect())
}
fn move_item(source: &Path, target: &Path) -> io::Result<()> {
    match fs::rename(source, target) {
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {
            if let Err(error) = copy_all(source, target) {
                let _ = remove_all(target);
                return Err(error);
            }
            remove_all(source)
        }
        moved => moved,
    }
}
fn copy_all(source: &Path, target: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    if metadata.is_symlink() {
        copy_link(source, target)
    } else if metadata.is_dir() {
        fs::create_dir(target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_all(&entry.path(), &target.join(entry.file_name()))?;
        }
        fs::set_permissions(target, metadata.permissions())
    } else {
        fs::copy(source, target).map(drop)
    }
}
#[cfg(unix)]
fn copy_link(source: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(source)?, target)
}
#[cfg(windows)]
fn copy_link(source: &Path, target: &Path) -> io::Result<()> {
    let link = fs::read_link(source)?;
    if fs::metadata(source).is_ok_and(|metadata| metadata.is_dir()) {
        std::os::windows::fs::symlink_dir(link, target)
    } else {
        std::os::windows::fs::symlink_file(link, target)
    }
}
fn remove_all(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}
fn name_taken(name: &OsStr) -> ErrorInfo {
    ErrorInfo {
        code: "nameTaken".into(),
        message: format!(
            "That folder already has an item named “{}”. Nothing was moved. Rename it or choose another folder.",
            name.to_string_lossy()
        ),
        details: None,
    }
}
fn into_itself(name: &OsStr) -> ErrorInfo {
    ErrorInfo {
        code: "moveIntoItself".into(),
        message: format!(
            "“{}” cannot be moved into itself. Nothing was moved. Choose another folder.",
            name.to_string_lossy()
        ),
        details: None,
    }
}
fn failed(path: &Path, error: io::Error) -> ErrorInfo {
    let name = path.file_name().unwrap_or(path.as_os_str());
    ErrorInfo {
        code: "moveFailed".into(),
        message: format!(
            "Mikasa could not move “{}”. Check that it still exists and that you can write to the folder, then try again.",
            name.to_string_lossy()
        ),
        details: Some(error.to_string()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn file(path: &Path, text: &str) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        path.to_path_buf()
    }
    #[test]
    fn moves_files_and_folders_and_returns_new_paths_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let photo = file(&dir.path().join("a/photo.jpg"), "photo");
        file(&dir.path().join("a/album/one.txt"), "one");
        let album = dir.path().join("a/album");
        let target = dir.path().join("b");
        fs::create_dir(&target).unwrap();
        let moved = move_into(&[photo.clone(), album.clone()], &target).unwrap();
        let target = fs::canonicalize(&target).unwrap();
        assert_eq!(moved, [target.join("photo.jpg"), target.join("album")]);
        assert_eq!(fs::read_to_string(&moved[0]).unwrap(), "photo");
        assert_eq!(fs::read_to_string(moved[1].join("one.txt")).unwrap(), "one");
        assert!(!photo.exists() && !album.exists());
    }
    #[test]
    fn a_taken_name_moves_nothing_and_keeps_the_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let first = file(&dir.path().join("a/first.txt"), "first");
        let report = file(&dir.path().join("a/report.txt"), "new");
        let existing = file(&dir.path().join("b/report.txt"), "old");
        let error = move_into(&[first.clone(), report.clone()], &dir.path().join("b")).unwrap_err();
        assert_eq!(error.code, "nameTaken");
        assert!(first.exists() && report.exists());
        assert_eq!(fs::read_to_string(existing).unwrap(), "old");
    }
    #[test]
    fn two_selected_items_with_the_same_name_move_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let one = file(&dir.path().join("a/notes.txt"), "a");
        let two = file(&dir.path().join("b/notes.txt"), "b");
        fs::create_dir(dir.path().join("c")).unwrap();
        let error = move_into(&[one.clone(), two.clone()], &dir.path().join("c")).unwrap_err();
        assert_eq!(error.code, "nameTaken");
        assert!(one.exists() && two.exists());
    }
    #[test]
    fn a_folder_cannot_move_into_itself() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("album/inner");
        fs::create_dir_all(&inner).unwrap();
        let error = move_into(&[dir.path().join("album")], &inner).unwrap_err();
        assert_eq!(error.code, "moveIntoItself");
        assert!(inner.exists());
    }
    #[test]
    fn items_already_in_the_folder_stay_where_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let photo = file(&dir.path().join("photo.jpg"), "photo");
        let moved = move_into(std::slice::from_ref(&photo), dir.path()).unwrap();
        assert_eq!(moved, [fs::canonicalize(&photo).unwrap()]);
        assert_eq!(fs::read_to_string(photo).unwrap(), "photo");
    }
    #[test]
    fn copies_a_tree_with_links_for_moves_across_drives() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("album");
        file(&source.join("deep/one.txt"), "one");
        #[cfg(unix)]
        std::os::unix::fs::symlink("deep/one.txt", source.join("link")).unwrap();
        let target = dir.path().join("copy");
        copy_all(&source, &target).unwrap();
        remove_all(&source).unwrap();
        assert_eq!(
            fs::read_to_string(target.join("deep/one.txt")).unwrap(),
            "one"
        );
        #[cfg(unix)]
        assert_eq!(fs::read_to_string(target.join("link")).unwrap(), "one");
        assert!(!source.exists());
    }
}
