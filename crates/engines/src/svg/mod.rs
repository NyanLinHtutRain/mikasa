//! SVG rendering with resvg, feeding the image encoders.
use image::{DynamicImage, RgbaImage};
use mikasa_core::errors::OpError;
use resvg::usvg::fontdb::Database;
use resvg::{tiny_skia, usvg};
use std::path::Path;
use std::sync::{Arc, OnceLock};
/// Longest side of an SVG without its own width or height, when no width is chosen.
const UNSIZED_SIDE: f32 = 2048.0;
pub const MAX_SIDE: u32 = 16384;
/// Renders `data` `width` pixels wide, or at its own size; `resources` resolves relative images.
pub fn render(
    data: &[u8],
    resources: Option<&Path>,
    width: Option<u32>,
) -> Result<DynamicImage, OpError> {
    let options = usvg::Options {
        resources_dir: resources.map(Path::to_path_buf),
        fontdb: fonts(),
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_data(data, &options).map_err(failed)?;
    let size = tree.size();
    let longest = size.width().max(size.height());
    let scale = match width {
        Some(width) => width as f32 / size.width(),
        None if has_own_size(data) => 1.0,
        None => UNSIZED_SIDE / longest,
    }
    .min(MAX_SIDE as f32 / longest);
    let pixels = |length: f32| (length * scale).round().max(1.0) as u32;
    let (width, height) = (pixels(size.width()), pixels(size.height()));
    let mut pixmap =
        tiny_skia::Pixmap::new(width, height).ok_or_else(|| failed("the SVG is too large"))?;
    let transform = tiny_skia::Transform::from_scale(
        width as f32 / size.width(),
        height as f32 / size.height(),
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    RgbaImage::from_raw(width, height, rgba)
        .map(DynamicImage::ImageRgba8)
        .ok_or_else(|| failed("resvg returned a short pixel buffer"))
}
/// True when the root element sets an absolute width or height.
fn has_own_size(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    let Ok(document) = roxmltree::Document::parse_with_options(text, options) else {
        return false;
    };
    let root = document.root_element();
    ["width", "height"]
        .into_iter()
        .filter_map(|name| root.attribute(name))
        .any(|value| !value.trim().ends_with('%'))
}
/// System fonts for SVG text, loaded once.
fn fonts() -> Arc<Database> {
    static FONTS: OnceLock<Arc<Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut database = Database::new();
            database.load_system_fonts();
            Arc::new(database)
        })
        .clone()
}
fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: "resvg".into(),
        details: details.to_string(),
    }
}
