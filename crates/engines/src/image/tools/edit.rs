use super::{Edited, Source, draw, transform};
use image::{DynamicImage, GenericImageView};
use mikasa_core::edit::{Adjust, ImageEdit};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{EditorKind, OptionField, OptionKind, OptionValues};

const EDIT: &str = "edit";

pub fn fields() -> Vec<OptionField> {
    vec![OptionField {
        key: EDIT.into(),
        label: "Edit".into(),
        kind: OptionKind::Edit {
            editor: EditorKind::Image,
        },
        default: None,
        visible_if: None,
    }]
}

/// Applies the editor's spec from `options` at full resolution; redacted outputs keep no metadata.
pub async fn run(
    ctx: &JobContext,
    mut source: Source,
    options: &OptionValues,
) -> Result<Edited, OpError> {
    let (width, height) = source.image.dimensions();
    let edit = ImageEdit::parse(options.get(EDIT), width, height)?;
    if !edit.redactions.is_empty() {
        source.metadata = None;
    }
    transform(ctx, source, "edited", move |image| apply(image, &edit)).await
}

fn apply(image: &DynamicImage, edit: &ImageEdit) -> Result<DynamicImage, OpError> {
    let image = adjust(image.clone(), &edit.adjust);
    let image = draw::apply(image, &edit.shapes, &edit.redactions)?;
    Ok(match edit.crop {
        Some(crop) => image.crop_imm(crop.x, crop.y, crop.width, crop.height),
        None => image,
    })
}

fn adjust(image: DynamicImage, adjust: &Adjust) -> DynamicImage {
    if adjust.is_identity() {
        return image;
    }
    let filter = Filter::new(adjust);
    let has_alpha = image.color().has_alpha();
    let channels = if has_alpha { 4 } else { 3 };
    let eight_bit = image.color().bytes_per_pixel() / image.color().channel_count() == 1;
    match (eight_bit, has_alpha) {
        (true, true) => {
            let mut pixels = image.into_rgba8();
            filter.bytes(&mut pixels, channels);
            DynamicImage::ImageRgba8(pixels)
        }
        (true, false) => {
            let mut pixels = image.into_rgb8();
            filter.bytes(&mut pixels, channels);
            DynamicImage::ImageRgb8(pixels)
        }
        (false, true) => {
            let mut pixels = image.into_rgba32f();
            filter.floats(&mut pixels, channels);
            DynamicImage::ImageRgba32F(pixels)
        }
        (false, false) => {
            let mut pixels = image.into_rgb32f();
            filter.floats(&mut pixels, channels);
            DynamicImage::ImageRgb32F(pixels)
        }
    }
}

/// The CSS filter chain `brightness(2^exposure) brightness() contrast() saturate()` in sRGB.
struct Filter {
    exposure: f32,
    brightness: f32,
    contrast: f32,
    saturation: f32,
}

impl Filter {
    fn new(adjust: &Adjust) -> Self {
        Self {
            exposure: adjust.exposure.exp2() as f32,
            brightness: adjust.brightness as f32,
            contrast: adjust.contrast as f32,
            saturation: adjust.saturation as f32,
        }
    }

    fn bytes(&self, samples: &mut [u8], channels: usize) {
        for pixel in samples.chunks_exact_mut(channels) {
            let rgb = self.apply([pixel[0], pixel[1], pixel[2]].map(|v| f32::from(v) / 255.0));
            for (sample, value) in pixel.iter_mut().zip(rgb) {
                *sample = (value * 255.0).round() as u8;
            }
        }
    }

    fn floats(&self, samples: &mut [f32], channels: usize) {
        for pixel in samples.chunks_exact_mut(channels) {
            let rgb = self.apply([pixel[0], pixel[1], pixel[2]].map(|v| v.clamp(0.0, 1.0)));
            pixel[..3].copy_from_slice(&rgb);
        }
    }

    // Each CSS filter function clamps its result, so every step clamps too.
    fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let clamp = |v: f32| v.clamp(0.0, 1.0);
        let [r, g, b] = rgb
            .map(|v| clamp(v * self.exposure))
            .map(|v| clamp(v * self.brightness))
            .map(|v| clamp((v - 0.5) * self.contrast + 0.5));
        let s = self.saturation;
        [
            (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b,
            (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b,
            (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b,
        ]
        .map(clamp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(brightness: f64, contrast: f64, saturation: f64, exposure: f64) -> Filter {
        Filter::new(&Adjust {
            brightness,
            contrast,
            saturation,
            exposure,
        })
    }

    #[test]
    fn identity_keeps_colors() {
        let rgb = [0.2, 0.5, 0.9];
        let out = filter(1.0, 1.0, 1.0, 0.0).apply(rgb);
        for (a, b) in out.iter().zip(rgb) {
            assert!((a - b).abs() < 1e-3);
        }
    }

    #[test]
    fn exposure_clamps_before_brightness() {
        let out = filter(0.5, 1.0, 1.0, 1.0).apply([0.8, 0.8, 0.8]);
        assert!((out[0] - 0.5).abs() < 1e-3);
    }

    #[test]
    fn zero_saturation_gives_gray() {
        let [r, g, b] = filter(1.0, 1.0, 0.0, 0.0).apply([1.0, 0.0, 0.0]);
        assert!((r - 0.213).abs() < 1e-3 && r == g && g == b);
    }

    #[test]
    fn contrast_spreads_around_the_middle() {
        let out = filter(1.0, 2.0, 1.0, 0.0).apply([0.25, 0.5, 0.75]);
        assert!(out[0].abs() < 1e-3 && (out[1] - 0.5).abs() < 1e-3 && (out[2] - 1.0).abs() < 1e-3);
    }
}
