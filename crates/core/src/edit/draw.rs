use serde::{Deserialize, Serialize};
use specta::Type;

use super::Rect;
use crate::operations::is_hex_color;

/// A mark drawn in `color` (`#rrggbb`); `size` is the line width or the text height in pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    pub kind: ShapeKind,
    pub color: String,
    pub size: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ShapeKind {
    /// One line of text whose top-left corner is `at`.
    Text {
        at: Point,
        text: String,
    },
    Rectangle {
        from: Point,
        to: Point,
    },
    Arrow {
        from: Point,
        to: Point,
    },
    Freehand {
        points: Vec<Point>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A box whose pixels are replaced in the output.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Redaction {
    pub area: Rect,
    pub style: RedactStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RedactStyle {
    Fill,
    Blur,
}

impl Shape {
    pub const SIZE_MAX: u32 = 1000;
    pub const TEXT_MAX: usize = 500;
    pub const POINTS_MAX: usize = 10_000;

    pub(super) fn is_valid(&self, width: u32, height: u32) -> bool {
        let inside = |point: &Point| {
            (0.0..=f64::from(width)).contains(&point.x)
                && (0.0..=f64::from(height)).contains(&point.y)
        };
        let placed = match &self.kind {
            ShapeKind::Text { at, text } => {
                !text.trim().is_empty()
                    && text.chars().count() <= Self::TEXT_MAX
                    && !text.contains(char::is_control)
                    && inside(at)
            }
            ShapeKind::Rectangle { from, to } | ShapeKind::Arrow { from, to } => {
                inside(from) && inside(to)
            }
            ShapeKind::Freehand { points } => {
                (1..=Self::POINTS_MAX).contains(&points.len()) && points.iter().all(inside)
            }
        };
        placed && is_hex_color(&self.color) && (1..=Self::SIZE_MAX).contains(&self.size)
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::{ImageEdit, RedactStyle};
    use crate::errors::OpError;
    use crate::operations::OptionValue;
    use serde_json::{Value, json};

    fn parse(value: Value) -> Result<ImageEdit, OpError> {
        ImageEdit::parse(Some(&OptionValue::Edit(value)), 10, 10)
    }

    fn shape(kind: &Value) -> Value {
        json!({ "shapes": [{ "kind": kind, "color": "#ff0000", "size": 2 }] })
    }

    #[test]
    fn reads_every_shape_and_redaction() {
        let kinds = [
            json!({ "type": "text", "at": { "x": 1, "y": 1 }, "text": "Hi" }),
            json!({ "type": "rectangle", "from": { "x": 1, "y": 1 }, "to": { "x": 9, "y": 9 } }),
            json!({ "type": "arrow", "from": { "x": 0, "y": 0 }, "to": { "x": 10, "y": 10 } }),
            json!({ "type": "freehand", "points": [{ "x": 1.5, "y": 2.5 }] }),
        ];
        for kind in kinds {
            assert_eq!(parse(shape(&kind)).unwrap().shapes.len(), 1, "{kind}");
        }
        let blur = json!({ "redactions": [{
            "area": { "x": 0, "y": 0, "width": 4, "height": 4 }, "style": "blur",
        }] });
        assert_eq!(parse(blur).unwrap().redactions[0].style, RedactStyle::Blur);
    }

    #[test]
    fn rejects_shapes_off_the_image_or_badly_styled() {
        let off = json!({ "type": "arrow", "from": { "x": 0, "y": 0 }, "to": { "x": 11, "y": 1 } });
        let blank = json!({ "type": "text", "at": { "x": 0, "y": 0 }, "text": " " });
        let no_points = json!({ "type": "freehand", "points": [] });
        for kind in [off, blank, no_points] {
            assert!(parse(shape(&kind)).is_err(), "{kind}");
        }
        let line = json!({ "type": "freehand", "points": [{ "x": 1, "y": 1 }] });
        for (color, size) in [("red", 2), ("#ff0000", 0), ("#ff0000", 1001)] {
            let value = json!({ "shapes": [{ "kind": line, "color": color, "size": size }] });
            assert!(parse(value).is_err(), "{color} {size}");
        }
    }

    #[test]
    fn rejects_redactions_outside_the_image() {
        let value = json!({ "redactions": [{
            "area": { "x": 8, "y": 0, "width": 4, "height": 4 }, "style": "fill",
        }] });
        assert!(matches!(parse(value), Err(OpError::InvalidOptions(_))));
    }
}
