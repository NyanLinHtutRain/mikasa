//! Engine adapters: one module per engine, each running its conversions and tools.
pub mod ffmpeg;
mod heif;
mod image;
mod metadata;
pub mod mupdf;
pub mod pandoc;
mod pdfwrite;
mod raw;
mod svg;
use mikasa_core::catalog::ConversionTable;
use mikasa_core::operations::{Registry, convert};
use std::sync::Arc;

pub use image::{ImagePreview, preview as image_preview};
/// Adds every engine's conversions and tools to `registry`.
pub fn register_all(registry: &mut Registry) {
    let mut table = ConversionTable::default();
    image::add_conversions(&mut table);
    pdfwrite::add_conversions(&mut table);
    mupdf::add_conversions(&mut table);
    ffmpeg::add_conversions(&mut table);
    convert::register(registry, Arc::new(table));
    image::register_tools(registry);
    mupdf::register_tools(registry);
    metadata::register(registry);
}
