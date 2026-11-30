//! Camera RAW decode with rawler (demosaic, white balance, sRGB), feeding the image encoders.
use image::DynamicImage;
use image::metadata::Orientation;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use rawler::decoders::RawDecodeParams;
use rawler::imgop::develop::RawDevelop;
use rawler::rawsource::RawSource;
pub const FORMATS: [Format; 10] = [
    Format::Dng,
    Format::Cr2,
    Format::Cr3,
    Format::Nef,
    Format::Arw,
    Format::Raf,
    Format::Orf,
    Format::Rw2,
    Format::Pef,
    Format::Srw,
];
/// Develops the main RAW image with the camera's orientation, which the caller applies.
pub fn decode(data: &[u8]) -> Result<(DynamicImage, Orientation), OpError> {
    let source = RawSource::new_from_slice(data);
    let params = RawDecodeParams::default();
    let raw = rawler::decode(&source, &params).map_err(failed)?;
    let image = RawDevelop::default()
        .develop_intermediate(&raw)
        .map_err(failed)?
        .to_dynamic_image()
        .ok_or_else(|| failed("rawler returned a short pixel buffer"))?;
    let exif = rawler::get_decoder(&source)
        .and_then(|decoder| decoder.raw_metadata(&source, &params))
        .ok()
        .and_then(|metadata| metadata.exif.orientation);
    let orientation = u8::try_from(exif.unwrap_or_else(|| raw.orientation.to_u16()))
        .ok()
        .and_then(Orientation::from_exif)
        .unwrap_or(Orientation::NoTransforms);
    Ok((image, orientation))
}
fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: "rawler".into(),
        details: details.to_string(),
    }
}
