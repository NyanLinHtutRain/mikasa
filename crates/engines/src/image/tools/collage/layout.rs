use crate::svg::MAX_SIDE;
use mikasa_core::errors::OpError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Layout {
    Grid,
    Row,
    Column,
}

#[derive(Debug, PartialEq)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, PartialEq)]
pub struct Plan {
    pub width: u32,
    pub height: u32,
    pub tiles: Vec<Tile>,
}

/// Places images of `sizes`: a row shares the smallest height, a column the smallest width, and
/// grid cells take the smallest width and height. Images never grow, and shrink to fit [`MAX_SIDE`].
pub fn plan(sizes: &[(u32, u32)], layout: Layout, spacing: u32) -> Result<Plan, OpError> {
    let count = sizes.len() as u32;
    let smallest =
        |side: fn(&(u32, u32)) -> u32| f64::from(sizes.iter().map(side).min().unwrap_or(1));
    let (min_width, min_height) = (smallest(|size| size.0), smallest(|size| size.1));
    let (columns, rows) = match layout {
        Layout::Row => (count, 1),
        Layout::Column => (1, count),
        Layout::Grid => {
            let columns = f64::from(count).sqrt().ceil() as u32;
            (columns, count.div_ceil(columns))
        }
    };
    let cells: Vec<(f64, f64)> = sizes
        .iter()
        .map(|&(width, height)| match layout {
            Layout::Row => (
                f64::from(width) * min_height / f64::from(height),
                min_height,
            ),
            Layout::Column => (min_width, f64::from(height) * min_width / f64::from(width)),
            Layout::Grid => (min_width, min_height),
        })
        .collect();
    let (content_width, content_height) = match layout {
        Layout::Row => (cells.iter().map(|cell| cell.0).sum(), min_height),
        Layout::Column => (min_width, cells.iter().map(|cell| cell.1).sum()),
        Layout::Grid => (min_width * f64::from(columns), min_height * f64::from(rows)),
    };
    let room = |cells: u32| f64::from(MAX_SIDE) - f64::from(spacing) * f64::from(cells + 1);
    let (room_x, room_y) = (room(columns), room(rows));
    if room_x < f64::from(columns) || room_y < f64::from(rows) {
        return Err(OpError::InvalidOptions(format!(
            "The spacing leaves no room for the images within {MAX_SIDE} pixels. Choose less spacing or fewer images."
        )));
    }
    let factor = 1f64
        .min(room_x / content_width)
        .min(room_y / content_height);
    let mut tiles = Vec::with_capacity(sizes.len());
    let (mut cursor, mut width, mut height) = (spacing, 0, 0);
    for ((&size, cell), index) in sizes.iter().zip(cells).zip(0u32..) {
        let cell = (side(cell.0 * factor), side(cell.1 * factor));
        let (x, y) = match layout {
            Layout::Row => (cursor, spacing),
            Layout::Column => (spacing, cursor),
            Layout::Grid => (
                spacing + index % columns * (cell.0 + spacing),
                spacing + index / columns * (cell.1 + spacing),
            ),
        };
        cursor += spacing
            + if layout == Layout::Column {
                cell.1
            } else {
                cell.0
            };
        width = width.max(x + cell.0 + spacing);
        height = height.max(y + cell.1 + spacing);
        tiles.push(fit(size, cell, (x, y)));
    }
    Ok(Plan {
        width,
        height,
        tiles,
    })
}

/// Rounds down so the canvas never passes [`MAX_SIDE`].
fn side(length: f64) -> u32 {
    ((length + 1e-6).floor() as u32).max(1)
}

/// The tile of an image of `size` fitted inside `cell` at `at`, centered.
fn fit((width, height): (u32, u32), cell: (u32, u32), at: (u32, u32)) -> Tile {
    let factor = (f64::from(cell.0) / f64::from(width)).min(f64::from(cell.1) / f64::from(height));
    let fitted =
        |length: u32, limit: u32| ((f64::from(length) * factor).round() as u32).clamp(1, limit);
    let (width, height) = (fitted(width, cell.0), fitted(height, cell.1));
    Tile {
        x: at.0 + (cell.0 - width) / 2,
        y: at.1 + (cell.1 - height) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(x: u32, y: u32, width: u32, height: u32) -> Tile {
        Tile {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_row_shares_the_smallest_height() {
        let plan = plan(&[(400, 300), (100, 200)], Layout::Row, 10).unwrap();
        assert_eq!(
            plan.tiles,
            [tile(10, 10, 266, 200), tile(286, 10, 100, 200)]
        );
        assert_eq!((plan.width, plan.height), (396, 220));
    }

    #[test]
    fn a_column_shares_the_smallest_width() {
        let plan = plan(&[(300, 400), (200, 100)], Layout::Column, 0).unwrap();
        assert_eq!(plan.tiles, [tile(0, 0, 200, 266), tile(0, 266, 200, 100)]);
        assert_eq!((plan.width, plan.height), (200, 366));
    }

    #[test]
    fn a_grid_centers_each_image_in_equal_cells() {
        let sizes = [(400, 300), (300, 400), (300, 300)];
        let plan = plan(&sizes, Layout::Grid, 5).unwrap();
        assert_eq!(
            plan.tiles,
            [
                tile(5, 42, 300, 225),
                tile(347, 5, 225, 300),
                tile(5, 310, 300, 300)
            ]
        );
        assert_eq!((plan.width, plan.height), (615, 615));
    }

    #[test]
    fn large_collages_shrink_to_the_size_limit() {
        let plan = plan(&[(10_000, 10_000); 4], Layout::Row, 0).unwrap();
        assert_eq!((plan.width, plan.height), (MAX_SIDE, MAX_SIDE / 4));
    }

    #[test]
    fn spacing_must_leave_room_for_the_images() {
        assert!(plan(&[(10, 10); 17], Layout::Row, 1000).is_err());
    }
}
