use super::*;
use std::fs;

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn write_and_commit(planner: &OutputPlanner, source: &Path, naming: Naming) -> PathBuf {
    let planned = planner.plan(source, naming).unwrap();
    fs::write(planned.path(), b"new").unwrap();
    planner.commit(planned).unwrap()
}

fn file_name(path: &Path) -> &str {
    path.file_name().unwrap().to_str().unwrap()
}

#[test]
fn naming_patterns() {
    let dir = tempfile::tempdir().unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let photo = dir.path().join("photo.heic");
    let report = dir.path().join("report.pdf");
    let cases = [
        (&photo, Naming::Converted(Format::Jpg), "photo.jpg"),
        (
            &photo,
            Naming::Suffixed {
                suffix: "compressed",
                format: Format::Jpg,
            },
            "photo-compressed.jpg",
        ),
        (
            &report,
            Naming::Part {
                index: 1,
                format: Format::Pdf,
            },
            "report-part1.pdf",
        ),
        (
            &report,
            Naming::Numbered {
                suffix: "snapshot",
                index: 2,
                format: Format::Png,
            },
            "report-snapshot2.png",
        ),
        (
            &report,
            Naming::Page {
                number: 3,
                format: Format::Png,
            },
            "report-page3.png",
        ),
        (
            &report,
            Naming::Sheet {
                name: "Q1/Q2: totals.".into(),
                format: Format::Csv,
            },
            "report-Q1_Q2_ totals.csv",
        ),
        (
            &report,
            Naming::Combined {
                suffix: "merged",
                format: Format::Pdf,
            },
            "report-merged.pdf",
        ),
        (
            &report,
            Naming::Named {
                name: "my.photos".into(),
                format: Format::TarGz,
            },
            "my.photos.tar.gz",
        ),
    ];
    for (source, naming, expected) in cases {
        let path = write_and_commit(&planner, source, naming);
        assert_eq!(path, dir.path().join(expected));
    }
}

#[test]
fn names_without_extension_and_with_many_dots() {
    let dir = tempfile::tempdir().unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let dotted = write_and_commit(
        &planner,
        &dir.path().join("my.photo.v2.heic"),
        Naming::Converted(Format::Jpg),
    );
    let plain = write_and_commit(
        &planner,
        &dir.path().join("README"),
        Naming::Converted(Format::Pdf),
    );
    assert_eq!(file_name(&dotted), "my.photo.v2.jpg");
    assert_eq!(file_name(&plain), "README.pdf");
}

#[test]
fn conflicts_are_numbered() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("photo.jpg"), b"original").unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let source = dir.path().join("photo.heic");
    let second = write_and_commit(&planner, &source, Naming::Converted(Format::Jpg));
    let third = write_and_commit(&planner, &source, Naming::Converted(Format::Jpg));
    assert_eq!(file_name(&second), "photo (2).jpg");
    assert_eq!(file_name(&third), "photo (3).jpg");
}

#[test]
fn open_plans_reserve_distinct_names() {
    let dir = tempfile::tempdir().unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let first = planner
        .plan(&dir.path().join("a.png"), Naming::Converted(Format::Jpg))
        .unwrap();
    let second = planner
        .plan(&dir.path().join("a.heic"), Naming::Converted(Format::Jpg))
        .unwrap();
    assert_eq!(file_name(&planner.commit(second).unwrap()), "a (2).jpg");
    assert_eq!(file_name(&planner.commit(first).unwrap()), "a.jpg");
}

#[test]
fn file_created_before_commit_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let planned = planner
        .plan(
            &dir.path().join("photo.heic"),
            Naming::Converted(Format::Jpg),
        )
        .unwrap();
    fs::write(planned.path(), b"new").unwrap();
    let intruder = dir.path().join("photo.jpg");
    fs::write(&intruder, b"someone else").unwrap();
    let committed = planner.commit(planned).unwrap();
    assert_eq!(file_name(&committed), "photo (2).jpg");
    assert_eq!(fs::read(&intruder).unwrap(), b"someone else");
    assert_eq!(fs::read(&committed).unwrap(), b"new");
}

#[test]
fn temp_file_is_hidden_in_the_target_folder() {
    let dir = tempfile::tempdir().unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let planned = planner
        .plan(
            &dir.path().join("photo.heic"),
            Naming::Converted(Format::Jpg),
        )
        .unwrap();
    let temp = file_name(planned.path());
    assert!(temp.starts_with(".photo.jpg.mikasa-") && temp.ends_with(".tmp"));
    assert_eq!(planned.path().parent(), Some(dir.path()));
}

#[test]
fn dropped_planner_leaves_no_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("photo.heic");
    fs::write(&source, b"original").unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let first = planner
        .plan(&source, Naming::Converted(Format::Jpg))
        .unwrap();
    let second = planner
        .plan(&source, Naming::Converted(Format::Png))
        .unwrap();
    fs::write(first.path(), b"partial").unwrap();
    assert_eq!(names(dir.path()).len(), 3);
    drop((first, second, planner));
    assert_eq!(names(dir.path()), ["photo.heic"]);
}

#[test]
fn fixed_folder_location() {
    let sources = tempfile::tempdir().unwrap();
    let outputs = tempfile::tempdir().unwrap();
    let planner = OutputPlanner::new(OutputLocation::Folder(outputs.path().to_path_buf()));
    let path = write_and_commit(
        &planner,
        &sources.path().join("clip.mov"),
        Naming::Converted(Format::Mp4),
    );
    assert_eq!(path, outputs.path().join("clip.mp4"));
    assert!(names(sources.path()).is_empty());
}

#[cfg(unix)]
#[test]
fn unwritable_folder_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let result = planner.plan(&locked.join("photo.heic"), Naming::Converted(Format::Jpg));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    match result {
        Err(OpError::FolderNotWritable { folder }) => assert_eq!(folder, locked),
        other => panic!("expected FolderNotWritable, got {other:?}"),
    }
}

#[test]
fn folders_are_numbered_on_conflict_and_never_replace() {
    let dir = tempfile::tempdir().unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let source = dir.path().join("photos.zip");
    fs::create_dir(dir.path().join("photos")).unwrap();
    fs::write(dir.path().join("photos (2)"), b"a file").unwrap();
    let planned = planner.plan_folder(&source, "photos".into()).unwrap();
    fs::write(planned.path().join("a.jpg"), b"new").unwrap();
    let committed = planner.commit_folder(planned).unwrap();
    assert_eq!(file_name(&committed), "photos (3)");
    assert_eq!(fs::read(committed.join("a.jpg")).unwrap(), b"new");
    assert_eq!(names(dir.path()), ["photos", "photos (2)", "photos (3)"]);
}

#[test]
fn dropped_folder_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let planner = OutputPlanner::new(OutputLocation::NextToOriginal);
    let planned = planner
        .plan_folder(&dir.path().join("a.tar"), "a".into())
        .unwrap();
    fs::write(planned.path().join("partial"), b"x").unwrap();
    drop(planned);
    assert!(names(dir.path()).is_empty());
}
