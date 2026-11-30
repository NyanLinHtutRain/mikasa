use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Files and folders the user picked in this session; commands accept no other inputs.
#[derive(Default)]
pub struct SessionPaths(Mutex<HashSet<PathBuf>>);

impl SessionPaths {
    /// Returns false when the path does not exist.
    pub fn select(&self, path: &Path) -> bool {
        let Ok(canonical) = fs::canonicalize(path) else {
            return false;
        };
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(canonical);
        true
    }

    pub fn is_selected(&self, path: &Path) -> bool {
        fs::canonicalize(path).is_ok_and(|canonical| {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&canonical)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_selected_paths_in_any_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.jpg");
        fs::write(&file, b"x").unwrap();
        let paths = SessionPaths::default();
        assert!(paths.select(&file));
        assert!(paths.is_selected(&dir.path().join(".").join("photo.jpg")));
    }

    #[test]
    fn rejects_unknown_and_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let selected = dir.path().join("a.txt");
        let other = dir.path().join("b.txt");
        fs::write(&selected, b"a").unwrap();
        fs::write(&other, b"b").unwrap();
        let paths = SessionPaths::default();
        paths.select(&selected);
        assert!(!paths.is_selected(&other));
        assert!(!paths.select(&dir.path().join("missing.txt")));
        assert!(!paths.is_selected(&dir.path().join("missing.txt")));
    }

    #[test]
    fn rejects_a_selected_file_after_it_is_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("gone.txt");
        fs::write(&file, b"x").unwrap();
        let paths = SessionPaths::default();
        paths.select(&file);
        fs::remove_file(&file).unwrap();
        assert!(!paths.is_selected(&file));
    }
}
