//! Edit specs the editors build and the engines apply.
mod draw;
mod media;

pub use draw::{Point, RedactStyle, Redaction, Shape, ShapeKind};
pub use media::{MediaRanges, TimeRange};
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

/// What the page organizer asks for: the output's pages, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PageEdit {
    pub pages: Vec<PageOp>,
}

/// One output page: a source page number from 1 and the degrees it turns clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PageOp {
    pub page: u32,
    #[serde(default)]
    pub rotate: u16,
}

impl PageEdit {
    /// Reads the spec from an option value and checks it against a document of `count` pages.
    pub fn parse(value: Option<&OptionValue>, count: u32) -> Result<Self, OpError> {
        let Some(OptionValue::Edit(value)) = value else {
            return Err(invalid_spec());
        };
        let edit: Self = serde_json::from_value(value.clone()).map_err(|_| invalid_spec())?;
        if edit.pages.is_empty() {
            return Err(OpError::InvalidOptions(
                "Keep at least one page. Open the organizer again.".into(),
            ));
        }
        let mut seen = vec![false; count as usize];
        for op in &edit.pages {
            let slot = op
                .page
                .checked_sub(1)
                .and_then(|i| seen.get_mut(i as usize));
            match slot {
                Some(seen) if !*seen && op.rotate % 90 == 0 && op.rotate < 360 => *seen = true,
                _ => return Err(invalid_spec()),
            }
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

    fn parse_pages(value: Value) -> Result<PageEdit, OpError> {
        PageEdit::parse(Some(&OptionValue::Edit(value)), 3)
    }

    #[test]
    fn accepts_reordered_rotated_and_dropped_pages() {
        let edit = parse_pages(json!({ "pages": [{ "page": 3, "rotate": 90 }, { "page": 1 }] }));
        let pages = edit.unwrap().pages;
        assert_eq!(
            pages,
            [
                PageOp {
                    page: 3,
                    rotate: 90
                },
                PageOp { page: 1, rotate: 0 }
            ]
        );
    }

    #[test]
    fn rejects_empty_repeated_missing_or_badly_turned_pages() {
        assert!(PageEdit::parse(None, 3).is_err());
        for pages in [
            json!([]),
            json!([{ "page": 1 }, { "page": 1 }]),
            json!([{ "page": 0 }]),
            json!([{ "page": 4 }]),
            json!([{ "page": 2, "rotate": 45 }]),
            json!([{ "page": 2, "rotate": 360 }]),
            json!("all"),
        ] {
            let result = parse_pages(json!({ "pages": pages }));
            assert!(matches!(result, Err(OpError::InvalidOptions(_))), "{pages}");
        }
    }
}
