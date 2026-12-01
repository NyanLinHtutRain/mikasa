use super::media::{args, ffmpeg, metadata, packets, read_tags};
use super::{TITLE, clip, setup};
use mikasa_core::catalog::Format;
use mikasa_core::operations::OptionValue;
use mikasa_core::sidecar::Sidecars;
use std::fs;
use std::path::{Path, PathBuf};

const LOCATION: &str = "+52.5000+013.4000/";

/// The test clip with an artist, a location, two chapters and JPEG cover art.
async fn tagged_mp4(sidecars: &Sidecars, dir: &Path) -> PathBuf {
    let clip = clip(sidecars, dir, Format::Mp4).await;
    let chapters = dir.join("chapters.txt");
    let chapter = |start, end, title| {
        format!("[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle={title}\n")
    };
    let text = [chapter(0, 500, "One"), chapter(500, 1000, "Two")].concat();
    fs::write(&chapters, format!(";FFMETADATA1\n{text}")).unwrap();
    let cover = dir.join("cover.jpg");
    let mut command = args(&["-f", "lavfi", "-i", "testsrc=size=64x64"]);
    command.extend(args(&["-frames:v", "1", "-f", "image2"]));
    command.push(cover.clone().into());
    ffmpeg(sidecars, command).await;
    let path = dir.join("trip.mp4");
    let mut command = args(&["-i"]);
    command.extend([clip.into(), "-i".into(), chapters.into(), "-i".into()]);
    command.push(cover.into());
    command.extend(args(&[
        "-map",
        "0:v",
        "-map",
        "0:a",
        "-map",
        "2",
        "-map_chapters",
        "1",
    ]));
    command.extend(args(&["-c", "copy", "-disposition:v:1", "attached_pic"]));
    command.extend(args(&["-metadata", "artist=Ada"]));
    command.extend(args(&[
        "-metadata",
        &format!("location={LOCATION}"),
        "-f",
        "mp4",
    ]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

fn action(name: &str) -> (&'static str, OptionValue) {
    ("action", OptionValue::Text(name.into()))
}

fn text(key: &'static str, value: &str) -> (&'static str, OptionValue) {
    (key, OptionValue::Text(value.into()))
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mp4_view_lists_tags_chapters_and_cover_art() {
    let (dir, sidecars) = setup();
    let input = tagged_mp4(&sidecars, dir.path()).await;
    let table = metadata(&sidecars, &input, &[action("view")]).await.table;
    let table = table.unwrap();
    let row = |name: &str| {
        let found = table.iter().find(|(field, _)| field == name);
        found.map(|(_, value)| value.as_str())
    };
    assert_eq!(row("Description: Title"), Some(TITLE));
    assert_eq!(row("Author: Artist"), Some("Ada"));
    assert_eq!(row("Location: Location"), Some(LOCATION));
    assert_eq!(row("Media: Chapters"), Some("2"));
    assert_eq!(row("Media: Cover art"), Some("JPEG, 64×64"));
    let first = table
        .iter()
        .position(|(field, _)| field.starts_with("Description"));
    let media = table
        .iter()
        .position(|(field, _)| field.starts_with("Media"));
    assert!(first < media, "{table:?}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mp4_edit_sets_fields_removes_location_and_keeps_the_rest() {
    let (dir, sidecars) = setup();
    let input = tagged_mp4(&sidecars, dir.path()).await;
    let original = fs::read(&input).unwrap();
    let options = [
        action("edit"),
        text("title", "Day trip"),
        text("date", "2024-05-31"),
        text("copyright", "Ada 2024"),
        ("removeGps", OptionValue::Bool(true)),
    ];
    let output = metadata(&sidecars, &input, &options).await.files.remove(0);
    assert_eq!(output.file_name().unwrap(), "trip-tagged.mp4");
    assert_eq!(fs::read(&input).unwrap(), original);
    let (info, tags) = read_tags(&sidecars, &output).await;
    let tag = |key: &str| tags.file.get(key).map(String::as_str);
    assert_eq!(tag("title"), Some("Day trip"));
    assert_eq!(tag("date"), Some("2024-05-31"));
    assert_eq!(tag("copyright"), Some("Ada 2024"));
    assert_eq!(tag("artist"), Some("Ada"));
    assert!(
        !tags.file.keys().any(|key| key.contains("location")),
        "{tags:?}"
    );
    assert_eq!(tags.chapters, 2);
    assert!(info.cover().is_some());
    for map in ["0:V", "0:a"] {
        let (before, after) = (
            packets(&sidecars, &input, map),
            packets(&sidecars, &output, map),
        );
        assert_eq!(after.await, before.await, "{map}");
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mp4_remove_all_drops_tags_chapters_and_cover_art_unless_kept() {
    let (dir, sidecars) = setup();
    let input = tagged_mp4(&sidecars, dir.path()).await;
    let output = metadata(&sidecars, &input, &[action("remove")]).await;
    let output = output.files[0].clone();
    assert_eq!(output.file_name().unwrap(), "trip-stripped.mp4");
    let (info, tags) = read_tags(&sidecars, &output).await;
    for key in ["title", "artist", "location", "encoder"] {
        assert!(!tags.file.contains_key(key), "{key}: {tags:?}");
    }
    assert_eq!(tags.chapters, 0);
    assert!(info.cover().is_none());
    assert!(info.video().is_some() && info.audio().is_some());
    assert_eq!(
        packets(&sidecars, &output, "0:V").await,
        packets(&sidecars, &input, "0:V").await
    );
    let keep = [
        action("remove"),
        ("removeChapters", OptionValue::Bool(false)),
        ("removeCover", OptionValue::Bool(false)),
    ];
    let kept = metadata(&sidecars, &input, &keep).await.files.remove(0);
    let (info, tags) = read_tags(&sidecars, &kept).await;
    assert!(!tags.file.contains_key("title"), "{tags:?}");
    assert_eq!(tags.chapters, 2);
    assert!(info.cover().is_some());
}

/// A phone-style MOV: Apple camera and location keys and a recording time.
async fn phone_mov(sidecars: &Sidecars, dir: &Path) -> PathBuf {
    let clip = clip(sidecars, dir, Format::Mp4).await;
    let path = dir.join("phone.mov");
    let mut command = args(&["-i"]);
    command.push(clip.into());
    command.extend(args(&["-c", "copy", "-movflags", "use_metadata_tags"]));
    command.extend(args(&["-metadata", "com.apple.quicktime.make=Apple"]));
    command.extend(args(&[
        "-metadata",
        &format!("com.apple.quicktime.location.ISO6709={LOCATION}"),
        "-metadata",
        "creation_time=2024-01-01T00:00:00Z",
        "-f",
        "mov",
    ]));
    command.push(path.clone().into());
    ffmpeg(sidecars, command).await;
    path
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mov_edit_keeps_the_recording_time_and_apple_tags() {
    let (dir, sidecars) = setup();
    let input = phone_mov(&sidecars, dir.path()).await;
    let options = [action("edit"), text("title", "Trip")];
    let output = metadata(&sidecars, &input, &options).await.files.remove(0);
    let (_, tags) = read_tags(&sidecars, &output).await;
    let tag = |key: &str| tags.file.get(key).map(String::as_str);
    assert_eq!(tag("title"), Some("Trip"), "{tags:?}");
    assert_eq!(tag("com.apple.quicktime.make"), Some("Apple"));
    assert_eq!(tag("com.apple.quicktime.location.ISO6709"), Some(LOCATION));
    let time = tag("creation_time").unwrap_or_default();
    assert!(time.starts_with("2024-01-01T00:00:00"), "{tags:?}");
}
