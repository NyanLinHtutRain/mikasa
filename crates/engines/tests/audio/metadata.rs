use super::media::{metadata, packets, read_tags, titles};
use super::{TITLE, convert_default, setup, tagged_mp3};
use mikasa_core::catalog::Format;
use mikasa_core::operations::OptionValue;
use std::fs;

fn action(name: &str) -> (&'static str, OptionValue) {
    ("action", OptionValue::Text(name.into()))
}

fn text(key: &'static str, value: &str) -> (&'static str, OptionValue) {
    (key, OptionValue::Text(value.into()))
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mp3_view_lists_tags_and_cover_art() {
    let (dir, sidecars) = setup();
    let input = tagged_mp3(&sidecars, dir.path()).await;
    let table = metadata(&sidecars, &input, &[action("view")]).await.table;
    let table = table.unwrap();
    for (field, value) in [
        ("Description: Title", TITLE),
        ("Author: Artist", "Mikasa"),
        ("Media: Cover art", "JPEG, 64×64"),
    ] {
        let row = (field.to_string(), value.to_string());
        assert!(table.contains(&row), "{field}: {table:?}");
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mp3_edit_sets_fields_and_keeps_the_rest() {
    let (dir, sidecars) = setup();
    let input = tagged_mp3(&sidecars, dir.path()).await;
    let original = fs::read(&input).unwrap();
    let options = [
        action("edit"),
        text("author", "Ada"),
        text("date", "2024-05-31 14:30"),
        text("description", "Morning take"),
    ];
    let output = metadata(&sidecars, &input, &options).await.files.remove(0);
    assert_eq!(output.file_name().unwrap(), "song-tagged.mp3");
    assert_eq!(fs::read(&input).unwrap(), original);
    let (info, tags) = read_tags(&sidecars, &output).await;
    let tag = |key: &str| tags.file.get(key).map(String::as_str);
    assert_eq!(tag("title"), Some(TITLE));
    assert_eq!(tag("artist"), Some("Ada"));
    assert_eq!(tag("date"), Some("2024-05-31T14:30:00"));
    assert_eq!(tag("comment"), Some("Morning take"));
    assert!(info.cover().is_some());
    assert_eq!(
        packets(&sidecars, &output, "0:a").await,
        packets(&sidecars, &input, "0:a").await
    );
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn mp3_remove_all_drops_tags_and_cover_art() {
    let (dir, sidecars) = setup();
    let input = tagged_mp3(&sidecars, dir.path()).await;
    let output = metadata(&sidecars, &input, &[action("remove")]).await;
    let output = output.files[0].clone();
    assert_eq!(output.file_name().unwrap(), "song-stripped.mp3");
    let (info, tags) = read_tags(&sidecars, &output).await;
    assert!(tags.file.is_empty(), "{tags:?}");
    assert!(info.cover().is_none());
    assert_eq!(
        packets(&sidecars, &output, "0:a").await,
        packets(&sidecars, &input, "0:a").await
    );
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn ogg_edits_land_on_the_stream_tags() {
    let (dir, sidecars) = setup();
    let mp3 = tagged_mp3(&sidecars, dir.path()).await;
    let ogg = convert_default(&sidecars, &mp3, Format::Ogg).await;
    let options = [action("edit"), text("title", "New name")];
    let output = metadata(&sidecars, &ogg, &options).await.files.remove(0);
    assert_eq!(titles(&sidecars, &output).await, ["New name"]);
}
