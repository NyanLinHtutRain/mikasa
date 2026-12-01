#[path = "common/jobs.rs"]
mod jobs;

use flate2::read::GzDecoder;
use mikasa_core::jobs::{Job, JobStatus};
use mikasa_core::operations::OptionValues;
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[derive(Debug, PartialEq)]
enum Node {
    Dir,
    File(Vec<u8>),
    Link(PathBuf),
}

type Tree = BTreeMap<String, Node>;

async fn create(operation: &str, inputs: &[&Path]) -> Vec<Job> {
    let bin = tempfile::tempdir().unwrap();
    let sidecars = Sidecars::new(bin.path().to_path_buf());
    let options = OptionValues::default();
    jobs::run(sidecars, operation, inputs, options, Settings::default()).await
}

fn output(job: &Job) -> PathBuf {
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.as_ref().unwrap().files[0].clone()
}

/// A nested folder with Unicode names, empty folders and, on Unix, a link to a folder outside it.
fn sample(root: &Path) -> PathBuf {
    let folder = root.join("Fotos ñ 写真");
    fs::create_dir_all(folder.join("año/深い/empty")).unwrap();
    fs::create_dir(folder.join("vacío")).unwrap();
    fs::write(folder.join("café.txt"), "crème brûlée").unwrap();
    fs::write(folder.join("año/深い/日本語.md"), "# 見出し\n").unwrap();
    fs::create_dir(root.join("outside")).unwrap();
    fs::write(root.join("outside/secret.txt"), "not followed").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("../outside", folder.join("link")).unwrap();
    folder
}

fn on_disk(root: &Path, path: &Path, tree: &mut Tree) {
    let name = path
        .strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let metadata = fs::symlink_metadata(path).unwrap();
    if metadata.is_symlink() {
        tree.insert(name, Node::Link(fs::read_link(path).unwrap()));
    } else if metadata.is_dir() {
        tree.insert(name, Node::Dir);
        for child in fs::read_dir(path).unwrap() {
            on_disk(root, &child.unwrap().path(), tree);
        }
    } else {
        tree.insert(name, Node::File(fs::read(path).unwrap()));
    }
}

fn zip_tree(path: &Path) -> Tree {
    let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut tree = Tree::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().trim_end_matches('/').to_owned();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        let node = if entry.is_dir() {
            Node::Dir
        } else if entry.is_symlink() {
            Node::Link(PathBuf::from(String::from_utf8(data).unwrap()))
        } else {
            Node::File(data)
        };
        assert!(tree.insert(name, node).is_none());
    }
    tree
}

fn tar_tree(reader: impl Read) -> Tree {
    let mut archive = tar::Archive::new(reader);
    let mut tree = Tree::new();
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let path = entry.path().unwrap();
        let name = path.to_string_lossy().trim_end_matches('/').to_owned();
        let node = match entry.header().entry_type() {
            tar::EntryType::Directory => Node::Dir,
            tar::EntryType::Symlink => Node::Link(entry.link_name().unwrap().unwrap().into()),
            _ => {
                let mut data = Vec::new();
                entry.read_to_end(&mut data).unwrap();
                Node::File(data)
            }
        };
        assert!(tree.insert(name, node).is_none());
    }
    tree
}

fn read_back(archive: &Path) -> Tree {
    let name = archive.to_string_lossy();
    if name.ends_with(".zip") {
        zip_tree(archive)
    } else if name.ends_with(".tar.gz") {
        tar_tree(GzDecoder::new(File::open(archive).unwrap()))
    } else {
        tar_tree(File::open(archive).unwrap())
    }
}

#[tokio::test]
async fn nested_folder_round_trips_in_every_format() {
    let dir = tempfile::tempdir().unwrap();
    let folder = sample(dir.path());
    let mut expected = Tree::new();
    on_disk(dir.path(), &folder, &mut expected);
    assert!(expected.contains_key("Fotos ñ 写真/año/深い/empty"));
    assert!(!expected.contains_key("Fotos ñ 写真/link/secret.txt"));
    for (operation, name) in [
        ("archive.zip", "Fotos ñ 写真.zip"),
        ("archive.tar", "Fotos ñ 写真.tar"),
        ("archive.targz", "Fotos ñ 写真.tar.gz"),
    ] {
        let jobs = create(operation, &[&folder]).await;
        let archive = output(&jobs[0]);
        assert_eq!(archive, dir.path().join(name));
        assert_eq!(read_back(&archive), expected, "{operation}");
    }
}

#[tokio::test]
async fn several_items_make_one_archive_named_after_their_folder() {
    let dir = tempfile::tempdir().unwrap();
    let trip = dir.path().join("Trip");
    fs::create_dir_all(trip.join("day1")).unwrap();
    let a = trip.join("a.jpg");
    let notes = trip.join("day1/notes.txt");
    fs::write(&a, "jpeg").unwrap();
    fs::write(&notes, "notes").unwrap();
    let jobs = create("archive.zip", &[&a, &notes]).await;
    assert_eq!(jobs.len(), 1);
    let archive = output(&jobs[0]);
    assert_eq!(archive, trip.join("Trip.zip"));
    let names: Vec<String> = read_back(&archive).into_keys().collect();
    assert_eq!(names, ["a.jpg", "day1/notes.txt"]);
    let again = output(&create("archive.zip", &[&a, &notes]).await[0]);
    assert_eq!(again, trip.join("Trip (2).zip"));
}
