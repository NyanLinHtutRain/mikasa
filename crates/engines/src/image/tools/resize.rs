use crate::image::options::{field, select, shown_when};
use crate::svg::MAX_SIDE;
use image::DynamicImage;
use image::imageops::FilterType;
use mikasa_core::errors::OpError;
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues};

const MODE: &str = "resizeMode";
const SIZE: &str = "size";
const PERCENT: &str = "percent";
const WIDTH: &str = "width";
const HEIGHT: &str = "height";
const KEEP_ASPECT: &str = "keepAspectRatio";

/// The new size of an image, resolved from the job's options.
#[derive(Clone, Copy)]
pub enum Resize {
    /// Fits inside the box when `keep_aspect` is on, else stretches to it.
    Box {
        width: u32,
        height: u32,
        keep_aspect: bool,
    },
    Percent(f64),
}

impl Resize {
    pub fn new(options: &OptionValues) -> Self {
        let side = |key| {
            options
                .number(key)
                .map_or(1, |side: f64| side.clamp(1.0, f64::from(MAX_SIDE)) as u32)
        };
        match options.text(MODE) {
            Some(PERCENT) => Resize::Percent(options.number(PERCENT).unwrap_or(100.0)),
            _ => Resize::Box {
                width: side(WIDTH),
                height: side(HEIGHT),
                keep_aspect: options.flag(KEEP_ASPECT) != Some(false),
            },
        }
    }

    pub fn apply(self, image: &DynamicImage) -> Result<DynamicImage, OpError> {
        let (width, height) = self.size(image.width(), image.height());
        if width.max(height) > u64::from(MAX_SIDE) {
            return Err(OpError::InvalidOptions(format!(
                "The resized image would be {width} × {height} pixels, more than {MAX_SIDE} on a side. Choose a smaller size."
            )));
        }
        Ok(scale_to(image, width as u32, height as u32))
    }

    fn size(self, width: u32, height: u32) -> (u64, u64) {
        let scaled = |side: u32, factor: f64| ((f64::from(side) * factor).round() as u64).max(1);
        match self {
            Resize::Box {
                width: box_width,
                height: box_height,
                keep_aspect: true,
            } => {
                let factor = (f64::from(box_width) / f64::from(width))
                    .min(f64::from(box_height) / f64::from(height));
                (scaled(width, factor), scaled(height, factor))
            }
            Resize::Box { width, height, .. } => (u64::from(width), u64::from(height)),
            Resize::Percent(percent) => {
                let factor = percent / 100.0;
                (scaled(width, factor), scaled(height, factor))
            }
        }
    }
}

/// Resamples `image` to exactly `width` × `height`.
pub fn scale_to(image: &DynamicImage, width: u32, height: u32) -> DynamicImage {
    if (width, height) == (image.width(), image.height()) {
        return image.clone();
    }
    image.resize_exact(width, height, FilterType::Lanczos3)
}

pub fn fields() -> Vec<OptionField> {
    let modes = [(SIZE, "Width and height"), (PERCENT, "Percentage")];
    let pixels = || OptionKind::Number {
        min: Some(1.0),
        max: Some(f64::from(MAX_SIDE)),
        step: 1.0,
        unit: Some("px".into()),
    };
    let percent = OptionKind::Number {
        min: Some(1.0),
        max: Some(1000.0),
        step: 1.0,
        unit: Some("%".into()),
    };
    let number = |value| Some(OptionValue::Number(value));
    let keep = field(
        KEEP_ASPECT,
        "Keep aspect ratio",
        OptionKind::Toggle,
        Some(OptionValue::Bool(true)),
    );
    vec![
        select(MODE, "Resize by", &modes, SIZE),
        shown_when(field(WIDTH, "Width", pixels(), number(1920.0)), MODE, SIZE),
        shown_when(
            field(HEIGHT, "Height", pixels(), number(1080.0)),
            MODE,
            SIZE,
        ),
        shown_when(keep, MODE, SIZE),
        shown_when(
            field(PERCENT, "Percentage", percent, number(50.0)),
            MODE,
            PERCENT,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fitted(width: u32, height: u32) -> Resize {
        Resize::Box {
            width,
            height,
            keep_aspect: true,
        }
    }

    #[test]
    fn keeping_the_aspect_ratio_fits_inside_the_box() {
        assert_eq!(fitted(100, 100).size(400, 200), (100, 50));
        assert_eq!(fitted(1000, 10).size(400, 200), (20, 10));
        assert_eq!(fitted(800, 800).size(400, 200), (800, 400));
    }

    #[test]
    fn sides_never_round_to_zero() {
        assert_eq!(fitted(10, 10).size(10_000, 1), (10, 1));
        assert_eq!(Resize::Percent(1.0).size(10, 10), (1, 1));
    }
}
