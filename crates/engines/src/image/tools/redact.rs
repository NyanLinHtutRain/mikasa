use image::Pixel;
use image::imageops::{self, FilterType};
use imageproc::definitions::Image;
use mikasa_core::edit::{RedactStyle, Redaction};

const BLOCK_MIN: u32 = 12;

/// Replaces every pixel in the redaction box, with `fill` or with a blur that keeps no detail.
pub fn apply<P: Pixel + 'static>(canvas: &mut Image<P>, redaction: &Redaction, fill: P) {
    let area = redaction.area;
    match redaction.style {
        RedactStyle::Fill => {
            for y in area.y..area.y + area.height {
                for x in area.x..area.x + area.width {
                    canvas.put_pixel(x, y, fill);
                }
            }
        }
        // Averaging into big blocks first means no original detail survives the blur.
        RedactStyle::Blur => {
            let region = imageops::crop_imm(canvas, area.x, area.y, area.width, area.height);
            let block = (area.width.max(area.height) / 8).max(BLOCK_MIN);
            let (columns, rows) = (area.width.div_ceil(block), area.height.div_ceil(block));
            let blocks = imageops::resize(&*region, columns, rows, FilterType::Triangle);
            let blurred = imageops::resize(&blocks, area.width, area.height, FilterType::Triangle);
            imageops::replace(canvas, &blurred, i64::from(area.x), i64::from(area.y));
        }
    }
}
