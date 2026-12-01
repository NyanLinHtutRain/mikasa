use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub(super) enum Kind {
    File(u64),
    Dir,
    Link(PathBuf),
}

/// One file, folder or link to store, with its path inside the archive.
pub(super) struct Entry {
    pub source: PathBuf,
    pub name: PathBuf,
    pub kind: Kind,
    pub modified: Option<SystemTime>,
}

/// Everything to store for a selection, and the name the archive gets.
pub(super) struct Selection {
    pub name: OsString,
    pub entries: Vec<Entry>,
    pub total: u64,
}

/// Walks `items` recursively without following links; entries are relative to the items' common parent.
pub(super) fn collect(items: &[PathBuf]) -> io::Result<Selection> {
    let parent = common_parent(items);
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let relative = parent
            .as_deref()
            .and_then(|parent| item.strip_prefix(parent).ok())
            .map(Path::to_path_buf)
            .or_else(|| item.file_name().map(PathBuf::from))
            .unwrap_or_else(|| item.clone());
        add(item, relative, &mut entries, &mut seen)?;
    }
    let parent_name = parent.as_deref().and_then(Path::file_name);
    let name = match (items.len() > 1, parent_name, entries.first()) {
        (true, Some(folder), _) => folder.to_os_string(),
        (_, _, Some(first)) => item_name(first),
        _ => OsString::from("Archive"),
    };
    let total = entries
        .iter()
        .map(|entry| match entry.kind {
            Kind::File(size) => size,
            _ => 0,
        })
        .sum();
    Ok(Selection {
        name,
        entries,
        total,
    })
}

/// A folder keeps its whole name; a file drops its extension.
fn item_name(entry: &Entry) -> OsString {
    let name = match entry.kind {
        Kind::Dir => entry.name.file_name(),
        _ => entry.name.file_stem(),
    };
    name.map_or_else(|| OsString::from("Archive"), OsString::from)
}

/// The deepest folder that holds every item, if they share one.
fn common_parent(items: &[PathBuf]) -> Option<PathBuf> {
    let mut parents = items.iter().map(|item| item.parent());
    let mut common = parents.next()??.to_path_buf();
    for parent in parents {
        let parent = parent?;
        while !parent.starts_with(&common) {
            if !common.pop() {
                return None;
            }
        }
    }
    (!common.as_os_str().is_empty()).then_some(common)
}

fn add(
    source: &Path,
    name: PathBuf,
    entries: &mut Vec<Entry>,
    seen: &mut HashSet<PathBuf>,
) -> io::Result<()> {
    if !seen.insert(name.clone()) {
        return Ok(());
    }
    let metadata = fs::symlink_metadata(source)?;
    let kind = if metadata.is_symlink() {
        Kind::Link(fs::read_link(source)?)
    } else if metadata.is_dir() {
        Kind::Dir
    } else if metadata.is_file() {
        Kind::File(metadata.len())
    } else {
        return Ok(());
    };
    let is_dir = matches!(kind, Kind::Dir);
    entries.push(Entry {
        source: source.to_path_buf(),
        name: name.clone(),
        kind,
        modified: metadata.modified().ok(),
    });
    if is_dir {
        let mut children = fs::read_dir(source)?
            .map(|child| child.map(|child| child.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        children.sort();
        for child in children {
            add(&source.join(&child), name.join(&child), entries, seen)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(selection: &Selection) -> Vec<String> {
        let name = |entry: &Entry| entry.name.to_string_lossy().replace('\\', "/");
        selection.entries.iter().map(name).collect()
    }

    #[test]
    fn one_item_names_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("my.photos");
        fs::create_dir_all(folder.join("empty")).unwrap();
        fs::write(folder.join("b.txt"), "b").unwrap();
        let selection = collect(std::slice::from_ref(&folder)).unwrap();
        assert_eq!(selection.name, "my.photos");
        let expected = ["my.photos", "my.photos/b.txt", "my.photos/empty"];
        assert_eq!(names(&selection), expected);
        assert_eq!(selection.total, 1);
        let file = dir.path().join("report.pdf");
        fs::write(&file, "pdf").unwrap();
        assert_eq!(collect(&[file]).unwrap().name, "report");
    }

    #[test]
    fn several_items_are_named_after_their_common_parent() {
        let dir = tempfile::tempdir().unwrap();
        let trip = dir.path().join("Trip");
        fs::create_dir_all(trip.join("day1")).unwrap();
        fs::create_dir_all(trip.join("day2")).unwrap();
        let a = trip.join("day1/a.jpg");
        let b = trip.join("day2/b.jpg");
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let selection = collect(&[a, b]).unwrap();
        assert_eq!(selection.name, "Trip");
        assert_eq!(names(&selection), ["day1/a.jpg", "day2/b.jpg"]);
    }

    #[test]
    fn items_inside_a_selected_folder_are_stored_once() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("docs");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.txt"), "a").unwrap();
        let selection = collect(&[folder.clone(), folder.join("a.txt")]).unwrap();
        assert_eq!(names(&selection), ["docs", "docs/a.txt"]);
    }
}
