use crate::support::{self, decode, jobs, options};
use image::{Rgba, RgbaImage};
use little_exif::exif_tag::ExifTag;
use little_exif::filetype::FileExtension;
use little_exif::metadata::Metadata;
use little_exif::rational::uR64;
use mikasa_core::catalog::Format;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{JobOutput, OptionValue};
use mikasa_core::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};

const FORMATS: [Format; 3] = [Format::Jpg, Format::Png, Format::Webp];
const XMP: &[u8] =
    b"<x:xmpmeta xmlns:x='adobe:ns:meta/'><exif:GPSLatitude>52,30N</exif:GPSLatitude></x:xmpmeta>";

fn container(format: Format) -> FileExtension {
    match format {
        Format::Jpg => FileExtension::JPEG,
        Format::Png => FileExtension::PNG {
            as_zTXt_chunk: false,
        },
        _ => FileExtension::WEBP,
    }
}

fn pixels(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        Rgba([(x * 16) as u8, (y * 16) as u8, 90, 255])
    })
}

/// A photo with camera, date and GPS fields, plus an XMP packet where the format has a simple place for one.
/// Square, because little_exif swaps the sides when it tags a lossless WebP.
fn tagged_photo(dir: &Path, format: Format) -> PathBuf {
    let mut bytes = support::encode(format, &pixels(16, 16));
    let mut metadata = Metadata::new();
    metadata.set_tag(ExifTag::Make("Canon".into()));
    metadata.set_tag(ExifTag::Model("EOS R6".into()));
    metadata.set_tag(ExifTag::SerialNumber("0123456789".into()));
    metadata.set_tag(ExifTag::DateTimeOriginal("2023:07:14 09:15:00".into()));
    metadata.set_tag(ExifTag::GPSLatitudeRef("N".into()));
    let degrees = [(52, 1), (30, 1), (125, 10)];
    let latitude = degrees.map(|(nominator, denominator)| uR64 {
        nominator,
        denominator,
    });
    metadata.set_tag(ExifTag::GPSLatitude(latitude.to_vec()));
    metadata
        .write_to_vec(&mut bytes, container(format))
        .unwrap();
    match format {
        Format::Jpg => insert_jpeg_xmp(&mut bytes),
        Format::Png => insert_png_xmp(&mut bytes),
        _ => {}
    }
    let path = dir.join(format!("photo.{}", format.extensions()[0]));
    fs::write(&path, bytes).unwrap();
    path
}

/// Puts the XMP segment before the EXIF one, which little_exif alone cannot read past.
fn insert_jpeg_xmp(bytes: &mut Vec<u8>) {
    let payload = [b"http://ns.adobe.com/xap/1.0/\0", XMP].concat();
    let mut segment = vec![0xFF, 0xE1];
    segment.extend(u16::try_from(payload.len() + 2).unwrap().to_be_bytes());
    segment.extend(payload);
    bytes.splice(2..2, segment);
}

fn insert_png_xmp(bytes: &mut Vec<u8>) {
    let data = [b"iTXt".as_slice(), b"XML:com.adobe.xmp\0\0\0\0\0", XMP].concat();
    let mut crc = flate2::Crc::new();
    crc.update(&data);
    let mut chunk = u32::try_from(data.len() - 4)
        .unwrap()
        .to_be_bytes()
        .to_vec();
    chunk.extend(data);
    chunk.extend(crc.sum().to_be_bytes());
    let after_header = 8 + 25;
    bytes.splice(after_header..after_header, chunk);
}

async fn run(input: &Path, entries: &[(&str, OptionValue)]) -> JobOutput {
    let job = jobs("meta.edit", &[input], options(entries), Settings::default())
        .await
        .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{input:?}: {:?}", job.error);
    job.output.unwrap()
}

async fn view(input: &Path) -> JobOutput {
    run(input, &[("action", OptionValue::Text("view".into()))]).await
}

fn table(output: &JobOutput) -> Vec<(String, String)> {
    output.table.clone().unwrap_or_default()
}

fn field<'a>(rows: &'a [(String, String)], key: &str) -> Option<&'a str> {
    rows.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn text(value: &str) -> OptionValue {
    OptionValue::Text(value.into())
}

#[tokio::test]
async fn view_lists_camera_dates_and_gps_fields() {
    for format in FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let rows = table(&view(&tagged_photo(dir.path(), format)).await);
        let expected = [
            ("Camera: Make", "Canon"),
            ("Camera: Model", "EOS R6"),
            ("Camera: Serial Number", "0123456789"),
            ("Dates: Date Time Original", "2023:07:14 09:15:00"),
            ("Location: GPS Latitude Ref", "N"),
            ("Location: GPS Latitude", "52, 30, 12.5"),
        ];
        for (key, value) in expected {
            assert_eq!(field(&rows, key), Some(value), "{format:?} {key}: {rows:?}");
        }
        let camera = rows.iter().position(|(k, _)| k.starts_with("Camera"));
        let location = rows.iter().position(|(k, _)| k.starts_with("Location"));
        assert!(camera < location, "{rows:?}");
    }
}

#[tokio::test]
async fn a_file_without_metadata_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "plain", Format::Png, &pixels(16, 8));
    let output = view(&input).await;
    assert_eq!(output.table, None);
    assert_eq!(output.text.as_deref(), Some("This file has no metadata."));
}

#[tokio::test]
async fn edit_round_trips_and_keeps_the_pixels() {
    for format in FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let input = tagged_photo(dir.path(), format);
        let original = fs::read(&input).unwrap();
        let output = run(
            &input,
            &[
                ("action", text("edit")),
                ("title", text("Harbour")),
                ("author", text("Ada Lovelace")),
                ("date", text("2024-05-31 14:30")),
                ("description", text("Boats at dawn")),
                ("copyright", text("© Ada")),
                ("removeGps", OptionValue::Bool(true)),
            ],
        )
        .await;
        let edited = &output.files[0];
        let name = format!("photo-tagged.{}", format.extensions()[0]);
        assert_eq!(edited.file_name().unwrap().to_str(), Some(name.as_str()));
        assert_eq!(
            fs::read(&input).unwrap(),
            original,
            "{format:?} original changed"
        );
        let rows = table(&view(edited).await);
        let expected = [
            ("Description: Title", "Harbour"),
            ("Author: Artist", "Ada Lovelace"),
            ("Dates: Date Time Original", "2024:05:31 14:30:00"),
            ("Description: Image Description", "Boats at dawn"),
            ("Author: Copyright", "© Ada"),
            ("Camera: Make", "Canon"),
        ];
        for (key, value) in expected {
            assert_eq!(field(&rows, key), Some(value), "{format:?} {key}: {rows:?}");
        }
        assert!(
            !rows.iter().any(|(k, _)| k.starts_with("Location")),
            "{rows:?}"
        );
        assert!(
            !contains(&fs::read(edited).unwrap(), b"GPSLatitude"),
            "{format:?}"
        );
        assert_eq!(decode(edited, format), decode(&input, format), "{format:?}");
    }
}

#[tokio::test]
async fn edit_tags_files_without_metadata() {
    for format in FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let input = support::write(dir.path(), "plain", format, &pixels(16, 8));
        let output = run(&input, &[("action", text("edit")), ("author", text("Ada"))]).await;
        let edited = &output.files[0];
        assert_eq!(
            field(&table(&view(edited).await), "Author: Artist"),
            Some("Ada")
        );
        assert_eq!(decode(edited, format), decode(&input, format), "{format:?}");
    }
}

#[tokio::test]
async fn remove_all_leaves_no_exif_xmp_or_gps() {
    for format in FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let input = tagged_photo(dir.path(), format);
        let output = run(&input, &[("action", text("remove"))]).await;
        let stripped = &output.files[0];
        let name = format!("photo-stripped.{}", format.extensions()[0]);
        assert_eq!(stripped.file_name().unwrap().to_str(), Some(name.as_str()));
        let bytes = fs::read(stripped).unwrap();
        assert!(!has_exif(&bytes, format), "{format:?}");
        for marker in [
            b"Exif".as_slice(),
            b"EXIF",
            b"eXIf",
            b"xmpmeta",
            b"Canon",
            b"GPS",
        ] {
            assert!(!contains(&bytes, marker), "{format:?} still has {marker:?}");
        }
        assert_eq!(view(stripped).await.table, None, "{format:?}");
        assert_eq!(
            decode(stripped, format),
            decode(&input, format),
            "{format:?}"
        );
    }
}

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

fn has_exif(bytes: &[u8], format: Format) -> bool {
    Metadata::new_from_vec(&bytes.to_vec(), container(format)).is_ok_and(|metadata| {
        metadata
            .get_ifds()
            .iter()
            .any(|ifd| !ifd.get_tags().is_empty())
    })
}
