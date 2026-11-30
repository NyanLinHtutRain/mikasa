use image::{DynamicImage, Rgb, RgbImage};
use mikasa_core::catalog::Format;
/// True for outputs that can store transparent pixels.
pub fn has_alpha(format: Format) -> bool {
    matches!(
        format,
        Format::Png | Format::Webp | Format::Heic | Format::Tiff | Format::Avif | Format::Gif
    )
}
pub fn parse_color(hex: &str) -> Option<Rgb<u8>> {
    let value = u32::from_str_radix(hex.strip_prefix('#')?, 16).ok()?;
    let [_, red, green, blue] = value.to_be_bytes();
    Some(Rgb([red, green, blue]))
}
/// Converts `image` to a pixel layout the encoder for `to` accepts.
pub fn prepare(image: DynamicImage, to: Format, background: Option<Rgb<u8>>) -> DynamicImage {
    if let Some(color) = background.filter(|_| image.color().has_alpha()) {
        return DynamicImage::ImageRgb8(flatten(&image, color));
    }
    match to {
        Format::Png | Format::Tiff => match image {
            DynamicImage::ImageRgb32F(_) => DynamicImage::ImageRgb16(image.to_rgb16()),
            DynamicImage::ImageRgba32F(_) => DynamicImage::ImageRgba16(image.to_rgba16()),
            image => image,
        },
        Format::Webp | Format::Heic | Format::Avif | Format::Gif if image.color().has_alpha() => {
            DynamicImage::ImageRgba8(image.to_rgba8())
        }
        _ => DynamicImage::ImageRgb8(image.to_rgb8()),
    }
}
pub fn flatten(image: &DynamicImage, background: Rgb<u8>) -> RgbImage {
    let rgba = image.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [red, green, blue, alpha] = rgba.get_pixel(x, y).0;
        let blend = |channel: u8, base: u8| {
            let alpha = u16::from(alpha);
            let mixed = u16::from(channel) * alpha + u16::from(base) * (255 - alpha);
            ((mixed + 127) / 255) as u8
        };
        Rgb([
            blend(red, background[0]),
            blend(green, background[1]),
            blend(blue, background[2]),
        ])
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    #[test]
    fn parses_hex_colors() {
        assert_eq!(parse_color("#1a2b3c"), Some(Rgb([0x1a, 0x2b, 0x3c])));
        assert_eq!(parse_color("1a2b3c"), None);
    }
    #[test]
    fn flattening_blends_with_the_background() {
        let pixels = RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 128]));
        let image = prepare(
            DynamicImage::ImageRgba8(pixels),
            Format::Jpg,
            Some(Rgb([0, 0, 255])),
        );
        assert_eq!(image.to_rgb8().get_pixel(0, 0).0, [128, 0, 127]);
    }
}
