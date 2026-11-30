use crate::image::options::select;
use image::DynamicImage;
use mikasa_core::operations::{OptionField, OptionValues};

const TURN: &str = "turn";
const CHOICES: [(&str, &str); 5] = [
    ("right", "Rotate 90° right"),
    ("left", "Rotate 90° left"),
    ("half", "Rotate 180°"),
    ("flipHorizontal", "Flip horizontal"),
    ("flipVertical", "Flip vertical"),
];

#[derive(Clone, Copy)]
pub enum Turn {
    Right,
    Left,
    Half,
    FlipHorizontal,
    FlipVertical,
}

impl Turn {
    pub fn new(options: &OptionValues) -> Self {
        match options.text(TURN) {
            Some("left") => Turn::Left,
            Some("half") => Turn::Half,
            Some("flipHorizontal") => Turn::FlipHorizontal,
            Some("flipVertical") => Turn::FlipVertical,
            _ => Turn::Right,
        }
    }

    pub fn apply(self, image: &DynamicImage) -> DynamicImage {
        match self {
            Turn::Right => image.rotate90(),
            Turn::Left => image.rotate270(),
            Turn::Half => image.rotate180(),
            Turn::FlipHorizontal => image.fliph(),
            Turn::FlipVertical => image.flipv(),
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Turn::FlipHorizontal | Turn::FlipVertical => "flipped",
            _ => "rotated",
        }
    }
}

pub fn fields() -> Vec<OptionField> {
    vec![select(TURN, "Turn", &CHOICES, "right")]
}
