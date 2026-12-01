use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use specta::Type;
use tempfile::{TempDir, TempPath};

use crate::catalog::Format;
use crate::errors::OpError;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum OutputLocation {
    NextToOriginal,
    Folder(PathBuf),
}

/// How an output name is derived from its source file's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Naming {
    /// `photo.heic` → `photo.jpg`
    Converted(Format),
    /// `photo.jpg` → `photo-compressed.jpg`
    Suffixed {
        suffix: &'static str,
        format: Format,
    },
    /// `report.pdf` → `report-part1.pdf`
    Part { index: u32, format: Format },
    /// `clip.mp4` → `clip-snapshot2.png`, for one of several outputs of a tool
    Numbered {
        suffix: &'static str,
        index: u32,
        format: Format,
    },
    /// `report.pdf` page 3 → `report-page3.png`
    Page { number: u32, format: Format },
    /// `book.xlsx` sheet `Sales` → `book-Sales.csv`
    Sheet { name: String, format: Format },
    /// First input `report.pdf` → `report-merged.pdf`
    Combined {
        suffix: &'static str,
        format: Format,
    },
    /// Items in `Vacation` → `Vacation.zip`, for outputs named after something other than the source
    Named { name: OsString, format: Format },
}

impl Naming {
    fn base(&self, stem: &OsStr) -> OsString {
        let mut base = stem.to_os_string();
        match self {
            Naming::Converted(_) => {}
            Naming::Named { name, .. } => base.clone_from(name),
            Naming::Suffixed { suffix, .. } | Naming::Combined { suffix, .. } => {
                base.push(format!("-{suffix}"));
            }
            Naming::Part { index, .. } => base.push(format!("-part{index}")),
            Naming::Numbered { suffix, index, .. } => base.push(format!("-{suffix}{index}")),
            Naming::Page { number, .. } => base.push(format!("-page{number}")),
            Naming::Sheet { name, .. } => base.push(format!("-{}", file_safe(name))),
        }
        base
    }

    fn format(&self) -> Format {
        match *self {
            Naming::Converted(format)
            | Naming::Suffixed { format, .. }
            | Naming::Part { format, .. }
            | Naming::Numbered { format, .. }
            | Naming::Page { format, .. }
            | Naming::Sheet { format, .. }
            | Naming::Combined { format, .. }
            | Naming::Named { format, .. } => format,
        }
    }
}

/// A reserved output: write to `path()`, then pass it to `OutputPlanner::commit`.
/// Dropping it without committing deletes the temp file.
#[derive(Debug)]
pub struct PlannedOutput {
    temp: TempPath,
    folder: PathBuf,
    base: OsString,
    extension: &'static str,
    number: u32,
}

impl PlannedOutput {
    pub fn path(&self) -> &Path {
        &self.temp
    }
}

/// A reserved output folder: fill `path()`, then pass it to `OutputPlanner::commit_folder`.
/// Dropping it without committing deletes the temp folder.
#[derive(Debug)]
pub struct PlannedFolder {
    temp: TempDir,
    folder: PathBuf,
    base: OsString,
    number: u32,
}

impl PlannedFolder {
    pub fn path(&self) -> &Path {
        self.temp.path()
    }
}

/// The only code that decides where outputs go and what they are called.
#[derive(Debug)]
pub struct OutputPlanner {
    location: OutputLocation,
    reserved: Mutex<HashSet<PathBuf>>,
}

impl OutputPlanner {
    pub fn new(location: OutputLocation) -> Self {
        Self {
            location,
            reserved: Mutex::default(),
        }
    }

    pub fn plan(&self, source: &Path, naming: Naming) -> Result<PlannedOutput, OpError> {
        let folder = self.folder_for(source);
        let base = naming.base(source.file_stem().unwrap_or(OsStr::new("output")));
        let extension = naming.format().extensions()[0];
        let (number, target) = self.reserve_free(&folder, &base, extension, 1);
        let temp = tempfile::Builder::new()
            .prefix(&temp_prefix(&target))
            .suffix(".tmp")
            .make_in(&folder, |path| {
                OpenOptions::new().write(true).create_new(true).open(path)
            })
            .map_err(|error| not_writable(error, &folder))?
            .into_temp_path();
        Ok(PlannedOutput {
            temp,
            folder,
            base,
            extension,
            number,
        })
    }

    /// Reserves a new folder called `name` (`archive (2)` on conflict) where `source`'s outputs go.
    pub fn plan_folder(&self, source: &Path, name: OsString) -> Result<PlannedFolder, OpError> {
        let folder = self.folder_for(source);
        let (number, target) = self.reserve_free(&folder, &name, "", 1);
        let temp = tempfile::Builder::new()
            .prefix(&temp_prefix(&target))
            .suffix(".tmp")
            .tempdir_in(&folder)
            .map_err(|error| not_writable(error, &folder))?;
        Ok(PlannedFolder {
            temp,
            folder,
            base: name,
            number,
        })
    }

    /// Moves the finished temp folder to its final name; a name taken meanwhile gets the next number.
    pub fn commit_folder(&self, planned: PlannedFolder) -> Result<PathBuf, OpError> {
        let PlannedFolder {
            temp,
            folder,
            base,
            mut number,
        } = planned;
        let mut target = candidate(&folder, &base, "", number);
        loop {
            match fs::rename(temp.path(), &target) {
                Ok(()) => {
                    let _ = temp.keep();
                    return Ok(target);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::AlreadyExists
                            | ErrorKind::DirectoryNotEmpty
                            | ErrorKind::NotADirectory
                    ) =>
                {
                    (number, target) = self.reserve_free(&folder, &base, "", number + 1);
                }
                Err(error) => return Err(OpError::Io(error)),
            }
        }
    }

    /// Moves the finished temp file to its final name, never replacing an existing file.
    pub fn commit(&self, planned: PlannedOutput) -> Result<PathBuf, OpError> {
        let PlannedOutput {
            mut temp,
            folder,
            base,
            extension,
            number,
        } = planned;
        let mut target = candidate(&folder, &base, extension, number);
        let mut number = number;
        loop {
            match temp.persist_noclobber(&target) {
                Ok(()) => return Ok(target),
                Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {
                    temp = error.path;
                    (number, target) = self.reserve_free(&folder, &base, extension, number + 1);
                }
                Err(error) => return Err(OpError::Io(error.error)),
            }
        }
    }

    fn folder_for(&self, source: &Path) -> PathBuf {
        match &self.location {
            OutputLocation::NextToOriginal => source
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .to_path_buf(),
            OutputLocation::Folder(folder) => folder.clone(),
        }
    }

    fn reserve_free(
        &self,
        folder: &Path,
        base: &OsStr,
        extension: &str,
        start: u32,
    ) -> (u32, PathBuf) {
        let mut reserved = self.reserved.lock().unwrap_or_else(PoisonError::into_inner);
        let mut number = start;
        loop {
            let path = candidate(folder, base, extension, number);
            if !reserved.contains(&path) && fs::symlink_metadata(&path).is_err() {
                reserved.insert(path.clone());
                return (number, path);
            }
            number += 1;
        }
    }
}

/// `name` with characters that some systems do not allow in file names replaced by `_`.
fn file_safe(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    safe.trim_end_matches(['.', ' ']).to_owned()
}

/// Temp names start with a dot and the final name, so they sort next to it and stay hidden.
fn temp_prefix(target: &Path) -> OsString {
    let mut prefix = OsString::from(".");
    prefix.push(target.file_name().unwrap_or_default());
    prefix.push(".mikasa-");
    prefix
}

fn not_writable(error: std::io::Error, folder: &Path) -> OpError {
    match error.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => OpError::FolderNotWritable {
            folder: folder.to_path_buf(),
        },
        _ => OpError::Io(error),
    }
}

/// `base.extension`, or just `base` for folders (empty extension), numbered from 2 on conflict.
fn candidate(folder: &Path, base: &OsStr, extension: &str, number: u32) -> PathBuf {
    let mut name = base.to_os_string();
    if number > 1 {
        name.push(format!(" ({number})"));
    }
    if !extension.is_empty() {
        name.push(".");
        name.push(extension);
    }
    folder.join(name)
}
