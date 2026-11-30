//! Edit specs the editors build and the engines apply.
mod draw;

pub use draw::{Point, RedactStyle, Redaction, Shape, ShapeKind};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::errors::OpError;
use crate::operations::OptionValue;

/// What the image editor asks for, in pixels of the upright full-resolution image.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageEdit {
    pub crop: Option<Rect>,
    pub adjust: Adjust,
    pub shapes: Vec<Shape>,
    pub redactions: Vec<Redaction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    fn fits(&self, width: u32, height: u32) -> bool {
        let fits = |start: u32, size: u32, limit: u32| {
            size > 0 && start.checked_add(size).is_some_and(|end| end <= limit)
        };
        fits(self.x, self.width, width) && fits(self.y, self.height, height)
    }
}

/// Factors as in the CSS `brightness`, `contrast` and `saturate` filters; exposure in stops.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Adjust {
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub exposure: f64,
}

impl Default for Adjust {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            exposure: 0.0,
        }
    }
}

impl Adjust {
    pub const FACTOR_MAX: f64 = 2.0;
    pub const EXPOSURE_STOPS: f64 = 2.0;

    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    fn is_valid(&self) -> bool {
        let factor = |value: f64| (0.0..=Self::FACTOR_MAX).contains(&value);
        factor(self.brightness)
            && factor(self.contrast)
            && factor(self.saturation)
            && (-Self::EXPOSURE_STOPS..=Self::EXPOSURE_STOPS).contains(&self.exposure)
    }
}

impl ImageEdit {
    pub const MARKS_MAX: usize = 1000;

    /// Reads the spec from an option value and checks it against an image of `width` × `height`.
    pub fn parse(value: Option<&OptionValue>, width: u32, height: u32) -> Result<Self, OpError> {
        let Some(OptionValue::Edit(value)) = value else {
            return Err(invalid_spec());
        };
        let edit: Self = serde_json::from_value(value.clone()).map_err(|_| invalid_spec())?;
        if edit.crop.is_some_and(|crop| !crop.fits(width, height)) {
            return Err(OpError::InvalidOptions(
                "The crop area is outside the image. Draw it again.".into(),
            ));
        }
        if edit.redactions.iter().any(|r| !r.area.fits(width, height)) {
            return Err(OpError::InvalidOptions(
                "A redaction box is outside the image. Draw it again.".into(),
            ));
        }
        let valid = edit.adjust.is_valid()
            && edit.shapes.len() <= Self::MARKS_MAX
            && edit.redactions.len() <= Self::MARKS_MAX
            && edit
                .shapes
                .iter()
                .all(|shape| shape.is_valid(width, height));
        if !valid {
            return Err(invalid_spec());
        }
        Ok(edit)
    }
}

fn invalid_spec() -> OpError {
    OpError::InvalidOptions(
        "The editor sent changes Mikasa cannot read. Open the editor again.".into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn parse(value: Value) -> Result<ImageEdit, OpError> {
        ImageEdit::parse(Some(&OptionValue::Edit(value)), 10, 10)
    }

    #[test]
    fn missing_fields_take_defaults() {
        let edit = parse(json!({})).unwrap();
        assert_eq!(edit, ImageEdit::default());
        assert!(edit.adjust.is_identity());
    }

    #[test]
    fn accepts_a_crop_inside_the_image() {
        let value = json!({ "crop": { "x": 2, "y": 0, "width": 8, "height": 10 } });
        let edit = parse(value).unwrap();
        assert_eq!(edit.crop.map(|crop| crop.width), Some(8));
    }

    #[test]
    fn rejects_crops_outside_the_image_or_empty() {
        for crop in [
            json!({ "x": 3, "y": 0, "width": 8, "height": 10 }),
            json!({ "x": 0, "y": 0, "width": 0, "height": 10 }),
            json!({ "x": 0, "y": u32::MAX, "width": 1, "height": 1 }),
        ] {
            let result = parse(json!({ "crop": crop }));
            assert!(matches!(result, Err(OpError::InvalidOptions(_))));
        }
    }

    #[test]
    fn rejects_adjustments_out_of_range_and_malformed_specs() {
        assert!(ImageEdit::parse(None, 10, 10).is_err());
        for value in [
            json!({ "adjust": { "brightness": 2.5 } }),
            json!({ "adjust": { "exposure": -3 } }),
            json!({ "crop": "everything" }),
        ] {
            let result = parse(value);
            assert!(matches!(result, Err(OpError::InvalidOptions(_))));
        }
    }
}
