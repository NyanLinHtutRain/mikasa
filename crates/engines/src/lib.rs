//! Engine adapters: one module per engine, each running its conversions and tools.
mod archive;
mod compress;
pub mod ffmpeg;
mod ghostscript;
mod heif;
mod image;
mod iwork;
pub mod libreoffice;
mod metadata;
pub mod mupdf;
pub mod pandoc;
mod pdfwrite;
mod pptx;
mod qr;
mod raw;
mod script;
mod sheets;
mod svg;
mod tidy;
use mikasa_core::catalog::ConversionTable;
use mikasa_core::operations::{Registry, convert};
use std::sync::Arc;

pub use image::{ImagePreview, preview as image_preview};
pub use iwork::pages_installed;
/// Adds every engine's conversions and tools to `registry`.
pub fn register_all(registry: &mut Registry) {
    let mut table = ConversionTable::default();
    image::add_conversions(&mut table);
    pdfwrite::add_conversions(&mut table);
    mupdf::add_conversions(&mut table);
    ghostscript::add_conversions(&mut table);
    iwork::add_conversions(&mut table);
    pandoc::add_conversions(&mut table);
    pptx::add_conversions(&mut table);
    libreoffice::add_conversions(&mut table);
    sheets::add_conversions(&mut table);
    iwork::add_exports(&mut table);
    ffmpeg::add_conversions(&mut table);
    convert::register(registry, Arc::new(table));
    archive::register(registry);
    image::register_tools(registry);
    mupdf::register_tools(registry);
    ffmpeg::register_tools(registry);
    ghostscript::register_tools(registry);
    metadata::register(registry);
    qr::register(registry);
    tidy::register(registry);
}
