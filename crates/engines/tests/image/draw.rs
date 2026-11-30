use crate::support::{self, decode, edit, noise};
use image::{Rgba, RgbaImage};
use mikasa_core::catalog::Format;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const RED: [u8; 4] = [255, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

async fn draw(kind: Value, color: &str, size: u32) -> RgbaImage {
    let dir = tempfile::tempdir().unwrap();
    let blank = RgbaImage::from_pixel(64, 64, Rgba(WHITE));
    let input = support::write(dir.path(), "blank", Format::Png, &blank);
    let shapes = json!({ "shapes": [{ "kind": kind, "color": color, "size": size }] });
    decode(&edit("image.annotate", &input, shapes).await, Format::Png)
}

fn point(x: u32, y: u32) -> Value {
    json!({ "x": x, "y": y })
}

#[tokio::test]
async fn rectangles_draw_an_outline() {
    let kind = json!({ "type": "rectangle", "from": point(10, 10), "to": point(50, 50) });
    let pixels = draw(kind, "#ff0000", 4).await;
    for (x, y) in [(10, 30), (50, 30), (30, 10), (30, 50)] {
        assert_eq!(pixels.get_pixel(x, y).0, RED, "({x}, {y})");
    }
    assert_eq!(pixels.get_pixel(30, 30).0, WHITE);
}

#[tokio::test]
async fn arrows_draw_a_line_and_a_head() {
    let kind = json!({ "type": "arrow", "from": point(4, 32), "to": point(60, 32) });
    let pixels = draw(kind, "#ff0000", 4).await;
    for (x, y) in [(20, 32), (58, 32), (46, 38), (46, 26)] {
        assert_eq!(pixels.get_pixel(x, y).0, RED, "({x}, {y})");
    }
    assert_eq!(pixels.get_pixel(20, 38).0, WHITE);
}

#[tokio::test]
async fn freehand_lines_follow_the_points() {
    let points = [point(10, 10), point(30, 20), point(50, 10)];
    let kind = json!({ "type": "freehand", "points": points });
    let pixels = draw(kind, "#ff0000", 3).await;
    for (x, y) in [(10, 10), (20, 15), (30, 20), (40, 15), (50, 10)] {
        assert_eq!(pixels.get_pixel(x, y).0, RED, "({x}, {y})");
    }
    assert_eq!(pixels.get_pixel(30, 40).0, WHITE);
}

#[tokio::test]
async fn text_is_drawn_from_its_top_left_corner() {
    let kind = json!({ "type": "text", "at": point(4, 4), "text": "Hi" });
    let pixels = draw(kind, "#000000", 32).await;
    let dark = |x: u32, y: u32| pixels.get_pixel(x, y).0[0] < 128;
    let inked = (4..40).flat_map(|x| (4..40).map(move |y| (x, y)));
    assert!(inked.filter(|&(x, y)| dark(x, y)).count() > 50);
    assert!((0..64).all(|x| !dark(x, 2) && !dark(x, 50)));
}

#[tokio::test]
async fn fill_redaction_replaces_every_pixel_in_the_box() {
    let dir = tempfile::tempdir().unwrap();
    let original = noise(32, 32);
    let input = support::write(dir.path(), "secret", Format::Png, &original);
    let area = json!({ "x": 8, "y": 8, "width": 16, "height": 16 });
    let redaction = json!({ "redactions": [{ "area": area, "style": "fill" }] });
    let pixels = decode(&edit("image.redact", &input, redaction).await, Format::Png);
    for (x, y, pixel) in pixels.enumerate_pixels() {
        let inside = (8..24).contains(&x) && (8..24).contains(&y);
        let expected = if inside {
            BLACK
        } else {
            original.get_pixel(x, y).0
        };
        assert_eq!(pixel.0, expected, "({x}, {y})");
    }
}

#[tokio::test]
async fn blur_redaction_leaves_no_detail_in_the_box() {
    let dir = tempfile::tempdir().unwrap();
    let original = noise(32, 32);
    let input = support::write(dir.path(), "secret", Format::Png, &original);
    let area = json!({ "x": 0, "y": 0, "width": 24, "height": 24 });
    let redaction = json!({ "redactions": [{ "area": area, "style": "blur" }] });
    let pixels = decode(&edit("image.redact", &input, redaction).await, Format::Png);
    let mut kept = 0;
    for y in 0..24 {
        for x in 0..24 {
            let pixel = pixels.get_pixel(x, y).0;
            kept += usize::from(pixel == original.get_pixel(x, y).0);
            let right = pixels.get_pixel((x + 1).min(23), y).0;
            let step = pixel.iter().zip(right).map(|(a, b)| a.abs_diff(b));
            assert!(step.max().unwrap() <= 24, "({x}, {y}) still has detail");
        }
    }
    assert!(kept < 10, "{kept} pixels kept their value");
    assert_eq!(pixels.get_pixel(28, 28), original.get_pixel(28, 28));
}

/// A JPG whose EXIF block holds an embedded thumbnail, returned with the thumbnail bytes.
fn jpg_with_thumbnail(dir: &Path) -> (PathBuf, Vec<u8>) {
    let thumbnail = support::encode(Format::Jpg, &RgbaImage::from_pixel(8, 8, Rgba(RED)));
    let thumbnail_at = 56u32;
    let mut tiff = b"II*\0".to_vec();
    tiff.extend(8u32.to_le_bytes());
    let entry = |tag: u16, kind: u16, value: u32| {
        [
            &tag.to_le_bytes()[..],
            &kind.to_le_bytes(),
            &1u32.to_le_bytes(),
            &value.to_le_bytes(),
        ]
        .concat()
    };
    tiff.extend(1u16.to_le_bytes());
    tiff.extend(entry(0x0112, 3, 1));
    tiff.extend(26u32.to_le_bytes());
    tiff.extend(2u16.to_le_bytes());
    tiff.extend(entry(0x0201, 4, thumbnail_at));
    tiff.extend(entry(0x0202, 4, thumbnail.len() as u32));
    tiff.extend(0u32.to_le_bytes());
    assert_eq!(tiff.len(), thumbnail_at as usize);
    tiff.extend(&thumbnail);
    let mut segment = vec![0xff, 0xe1];
    segment.extend((u16::try_from(tiff.len() + 8).unwrap()).to_be_bytes());
    segment.extend(b"Exif\0\0");
    segment.extend(tiff);
    let mut bytes = support::encode(Format::Jpg, &noise(32, 32));
    bytes.splice(2..2, segment);
    let path = dir.join("photo.jpg");
    fs::write(&path, bytes).unwrap();
    (path, thumbnail)
}

#[tokio::test]
async fn redacted_output_drops_the_exif_thumbnail() {
    let dir = tempfile::tempdir().unwrap();
    let (input, thumbnail) = jpg_with_thumbnail(dir.path());
    let has = |data: &[u8], part: &[u8]| data.windows(part.len()).any(|window| window == part);
    let line = json!({ "type": "freehand", "points": [point(1, 1)] });
    let shapes = json!({ "shapes": [{ "kind": line, "color": "#000000", "size": 1 }] });
    let annotated = fs::read(edit("image.annotate", &input, shapes).await).unwrap();
    assert!(
        has(&annotated, b"Exif\0\0"),
        "metadata is kept without redactions"
    );
    let area = json!({ "x": 0, "y": 0, "width": 4, "height": 4 });
    let redaction = json!({ "redactions": [{ "area": area, "style": "fill" }] });
    let redacted_path = edit("image.redact", &input, redaction).await;
    let redacted = fs::read(&redacted_path).unwrap();
    assert!(!has(&redacted, b"Exif\0\0"));
    assert!(!has(&redacted, &thumbnail));
    assert_eq!(decode(&redacted_path, Format::Jpg).dimensions(), (32, 32));
}
