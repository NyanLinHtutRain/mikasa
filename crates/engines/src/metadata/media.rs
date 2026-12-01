//! The video and audio backend: ffprobe reads the tags, ffmpeg copies the streams with new tags.
use super::Removal;
use super::changes::{Changes, Date};
use super::group::{Group, table};
use crate::ffmpeg::COVER_OUTPUTS;
use crate::ffmpeg::containers::Container;
use crate::ffmpeg::probe::{MediaInfo, StreamKind};
use crate::ffmpeg::tags::{Tags, probe_tags};
use mikasa_core::catalog::{Family, Format};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;

pub fn supports(format: Format) -> bool {
    matches!(format.family(), Family::Video | Family::Audio) && Container::of(format).is_some()
}

/// The file's tags as `Group: Field` rows, plus its chapter count and cover art.
pub async fn view(
    ctx: &JobContext,
    input: &Path,
    format: Format,
) -> Result<Vec<(String, String)>, OpError> {
    let (info, tags) = probe_tags(ctx.sidecars(), input, ctx.cancel_token()).await?;
    let mut rows: Vec<_> = own_tags(&info, &tags, format)
        .iter()
        .map(|(key, value)| (group(key), name(key), value.clone()))
        .collect();
    if tags.chapters > 0 {
        rows.push((Group::Media, "Chapters".into(), tags.chapters.to_string()));
    }
    if let Some(cover) = info.cover() {
        let kind = match cover.codec.as_str() {
            "mjpeg" => "JPEG",
            "png" => "PNG",
            other => other,
        };
        let size = cover.width.zip(cover.height);
        let value = size.map_or(kind.into(), |(width, height)| {
            format!("{kind}, {width}×{height}")
        });
        rows.push((Group::Media, "Cover art".into(), value));
    }
    Ok(table(rows))
}

/// Copies `input` to `output` with the tags `changes` names set and the others kept.
pub async fn edit(
    ctx: &JobContext,
    input: &Path,
    format: Format,
    changes: &Changes,
    output: &Path,
) -> Result<(), OpError> {
    let (info, tags) = probe_tags(ctx.sidecars(), input, ctx.cancel_token()).await?;
    let mut args = streams(input, &info, format, true)?;
    let target = if on_stream(format) {
        "-metadata:s:a:0"
    } else {
        "-metadata"
    };
    let current = own_tags(&info, &tags, format);
    for (key, value) in edits(changes, current) {
        args.extend([target.into(), format!("{key}={value}").into()]);
    }
    if matches!(format, Format::Mp4 | Format::Mov) && current.keys().any(|key| key.contains('.')) {
        // Without this the muxer drops keys it does not know, such as Apple's camera tags.
        args.extend(strings(&["-movflags", "use_metadata_tags"]));
    }
    if format == Format::Aiff {
        // AIFF's own chunks hold no artist or date; an ID3 chunk holds every tag.
        args.extend(["-write_id3v2".into(), "1".into()]);
    }
    run(ctx, args, &info, format, output).await
}

/// Copies `input` to `output` without file and stream tags, and without chapters and cover art when `removal` says so.
pub async fn remove(
    ctx: &JobContext,
    input: &Path,
    format: Format,
    removal: Removal,
    output: &Path,
) -> Result<(), OpError> {
    let info = crate::ffmpeg::probe::probe(ctx.sidecars(), input, ctx.cancel_token()).await?;
    let mut args = streams(input, &info, format, !removal.cover)?;
    args.extend(strings(&["-map_metadata:g", "-1", "-map_metadata:s", "-1"]));
    if removal.chapters {
        args.extend(strings(&["-map_chapters", "-1"]));
    }
    run(ctx, args, &info, format, output).await
}

/// Ogg and Opus keep their tags on the audio stream, not the file.
fn on_stream(format: Format) -> bool {
    matches!(format, Format::Ogg | Format::Opus)
}

fn own_tags<'a>(info: &MediaInfo, tags: &'a Tags, format: Format) -> &'a BTreeMap<String, String> {
    let stream = info
        .audio()
        .filter(|_| on_stream(format))
        .and_then(|audio| tags.streams.get(audio.index));
    stream.unwrap_or(&tags.file)
}

/// The tags to write: the changed fields, the recording time ffmpeg would drop, and every location tag emptied, which deletes it.
fn edits(changes: &Changes, current: &BTreeMap<String, String>) -> Vec<(String, String)> {
    let fields = [
        ("title", changes.title.clone()),
        ("artist", changes.author.clone()),
        ("date", changes.date.map(iso_date)),
        ("comment", changes.description.clone()),
        ("copyright", changes.copyright.clone()),
    ];
    let mut edits: Vec<_> = fields
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_string(), value?)))
        .collect();
    let recorded = current
        .get("creation_time")
        .filter(|_| changes.date.is_none());
    if let Some(time) = recorded.and_then(|time| time.split(';').next()) {
        edits.push(("creation_time".into(), time.into()));
    }
    if changes.remove_gps {
        let location = current
            .keys()
            .filter(|key| key.to_ascii_lowercase().contains("location"));
        edits.extend(location.map(|key| (key.clone(), String::new())));
    }
    edits
}

fn iso_date(date: Date) -> String {
    let Date {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = date;
    let day = format!("{year:04}-{month:02}-{day:02}");
    if (hour, minute, second) == (0, 0, 0) {
        day
    } else {
        format!("{day}T{hour:02}:{minute:02}:{second:02}")
    }
}

/// Reads `input` and copies its video, audio and subtitle streams, and its cover art when `cover` is set.
/// Data tracks such as timecodes are left out; the muxer rebuilds chapter tracks from the chapters.
fn streams(
    input: &Path,
    info: &MediaInfo,
    format: Format,
    cover: bool,
) -> Result<Vec<OsString>, OpError> {
    let container = Container::of(format).ok_or(OpError::Unsupported)?;
    let video = container.video.is_some();
    let holds_cover =
        COVER_OUTPUTS.contains(&format) || matches!(format, Format::Mp4 | Format::Mov);
    let mut args = vec!["-i".into(), input.into()];
    for stream in &info.streams {
        let kept = match stream.kind {
            StreamKind::Audio => true,
            StreamKind::Video | StreamKind::Subtitle => video,
            StreamKind::Cover => cover && holds_cover,
            StreamKind::Other => false,
        };
        if kept {
            args.extend(["-map".into(), format!("0:{}", stream.index).into()]);
        }
    }
    if container.muxer == "matroska" {
        args.extend(strings(&["-map", "0:t?"]));
    }
    args.extend(strings(&["-c", "copy"]));
    Ok(args)
}

/// Writes `output`; bitexact keeps ffmpeg from adding its own encoder tag.
async fn run(
    ctx: &JobContext,
    mut args: Vec<OsString>,
    info: &MediaInfo,
    format: Format,
    output: &Path,
) -> Result<(), OpError> {
    let container = Container::of(format).ok_or(OpError::Unsupported)?;
    args.extend(strings(&["-fflags", "+bitexact", "-f", container.muxer]));
    args.push(output.into());
    let report = |fraction| ctx.progress(fraction, None);
    crate::ffmpeg::run(
        ctx.sidecars(),
        &args,
        info.duration,
        ctx.cancel_token(),
        report,
    )
    .await
}

fn strings(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// `album_artist` reads as `Album artist`; dotted keys such as Apple's stay as they are.
fn name(key: &str) -> String {
    if key.contains('.') {
        return key.into();
    }
    let words = key.to_lowercase().replace(['_', '-'], " ");
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn group(key: &str) -> Group {
    let key = key.to_ascii_lowercase();
    match key.as_str() {
        key if key.contains("location") => Group::Location,
        key if key.contains("date") || key == "creation_time" || key == "year" => Group::Dates,
        "artist" | "album_artist" | "author" | "composer" | "performer" | "copyright"
        | "publisher" | "encoded_by" => Group::Author,
        "encoder" | "software" | "vendor_id" => Group::Software,
        "major_brand" | "minor_version" | "compatible_brands" => Group::Media,
        _ => Group::Description,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_set_the_changed_fields_and_empty_every_location_tag() {
        let changes = Changes {
            title: Some("Trip".into()),
            description: Some("Day one".into()),
            date: Some(Date {
                year: 2024,
                month: 5,
                day: 31,
                hour: 14,
                minute: 30,
                second: 0,
            }),
            remove_gps: true,
            ..Changes::default()
        };
        let current = BTreeMap::from([
            ("LOCATION".to_string(), "+52.5+013.4/".to_string()),
            ("location-eng".to_string(), "+52.5+013.4/".to_string()),
            ("artist".to_string(), "Ada".to_string()),
            (
                "creation_time".to_string(),
                "2024-01-01T00:00:00Z".to_string(),
            ),
        ]);
        let edits = edits(&changes, &current);
        let pairs: Vec<_> = edits
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("title", "Trip"),
                ("date", "2024-05-31T14:30:00"),
                ("comment", "Day one"),
                ("LOCATION", ""),
                ("location-eng", ""),
            ]
        );
    }

    #[test]
    fn edits_keep_the_first_recording_time_when_the_date_is_unchanged() {
        let changes = Changes {
            title: Some("Trip".into()),
            ..Changes::default()
        };
        let time = "2024-01-01T00:00:00.000000Z;2024-01-01T00:00:00Z";
        let current = BTreeMap::from([("creation_time".to_string(), time.to_string())]);
        let edits = edits(&changes, &current);
        assert_eq!(
            edits[1],
            ("creation_time".into(), "2024-01-01T00:00:00.000000Z".into())
        );
    }

    #[test]
    fn a_date_without_a_time_is_just_the_day() {
        let date = Date {
            year: 2023,
            month: 1,
            day: 9,
            hour: 0,
            minute: 0,
            second: 0,
        };
        assert_eq!(iso_date(date), "2023-01-09");
    }

    #[test]
    fn keys_read_as_words_in_their_group() {
        assert_eq!(name("album_artist"), "Album artist");
        assert_eq!(name("ARTIST"), "Artist");
        assert_eq!(
            name("com.apple.quicktime.location.ISO6709"),
            "com.apple.quicktime.location.ISO6709"
        );
        assert!(group("ARTIST") == Group::Author);
        assert!(group("creation_time") == Group::Dates);
        assert!(group("location-eng") == Group::Location);
        assert!(group("genre") == Group::Description);
    }
}
