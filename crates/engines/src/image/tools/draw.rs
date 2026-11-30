use super::{failed, pixels, redact};
use ab_glyph::{Font, FontRef, PxScale};
use image::{DynamicImage, Pixel, Primitive};
use imageproc::definitions::{Clamp, Image};
use imageproc::drawing::{draw_filled_circle_mut, draw_polygon_mut, draw_text_mut};
use imageproc::point::Point as Vertex;
use mikasa_core::edit::{Point, Redaction, Shape, ShapeKind};
use mikasa_core::errors::OpError;

const FONT: &[u8] = include_bytes!("../../../fonts/Tuffy.ttf");

/// Burns `shapes`, then `redactions`, into the pixels of `image`.
pub fn apply(
    image: DynamicImage,
    shapes: &[Shape],
    redactions: &[Redaction],
) -> Result<DynamicImage, OpError> {
    if shapes.is_empty() && redactions.is_empty() {
        return Ok(image);
    }
    let font = FontRef::try_from_slice(FONT).map_err(failed)?;
    let opaque = !image.color().has_alpha();
    let deep = image.color().bytes_per_pixel() / image.color().channel_count() > 1;
    let marked = if deep {
        let mut canvas = image.into_rgba16();
        mark(&mut canvas, &font, shapes, redactions);
        DynamicImage::ImageRgba16(canvas)
    } else {
        let mut canvas = image.into_rgba8();
        mark(&mut canvas, &font, shapes, redactions);
        DynamicImage::ImageRgba8(canvas)
    };
    Ok(match (opaque, deep) {
        (true, true) => DynamicImage::ImageRgb16(marked.into_rgb16()),
        (true, false) => DynamicImage::ImageRgb8(marked.into_rgb8()),
        (false, _) => marked,
    })
}

fn mark<P>(canvas: &mut Image<P>, font: &FontRef, shapes: &[Shape], redactions: &[Redaction])
where
    P: Pixel + 'static,
    P::Subpixel: Into<f32> + Clamp<f32>,
{
    for shape in shapes {
        let [red, green, blue] = pixels::parse_color(&shape.color).map_or([0; 3], |rgb| rgb.0);
        let color = opaque_color::<P>([red, green, blue]);
        draw(canvas, font, shape, color);
    }
    for redaction in redactions {
        redact::apply(canvas, redaction, opaque_color::<P>([0; 3]));
    }
}

fn opaque_color<P>(rgb: [u8; 3]) -> P
where
    P: Pixel,
    P::Subpixel: Into<f32> + Clamp<f32>,
{
    let max: f32 = P::Subpixel::DEFAULT_MAX_VALUE.into();
    let [red, green, blue] = rgb.map(|value| f32::from(value) / 255.0 * max);
    let channels = [red, green, blue, max].map(<P::Subpixel as Clamp<f32>>::clamp);
    *P::from_slice(&channels)
}

fn draw<P>(canvas: &mut Image<P>, font: &FontRef, shape: &Shape, color: P)
where
    P: Pixel + 'static,
    P::Subpixel: Into<f32> + Clamp<f32>,
{
    let width = shape.size as f32;
    let at = |point: &Point| (point.x as f32, point.y as f32);
    match &shape.kind {
        ShapeKind::Text { at: corner, text } => {
            let (x, y) = at(corner);
            let em = font.units_per_em().unwrap_or(1000.0);
            let scale = PxScale::from(width * font.height_unscaled() / em);
            draw_text_mut(canvas, color, x as i32, y as i32, scale, font, text);
        }
        ShapeKind::Rectangle { from, to } => {
            let ((left, top), (right, bottom)) = (at(from), at(to));
            let corners = [(left, top), (right, top), (right, bottom), (left, bottom)];
            stroke(
                canvas,
                &[&corners[..], &corners[..1]].concat(),
                width,
                color,
            );
        }
        ShapeKind::Arrow { from, to } => arrow(canvas, at(from), at(to), width, color),
        ShapeKind::Freehand { points } => {
            let points: Vec<_> = points.iter().map(at).collect();
            stroke(canvas, &points, width, color);
        }
    }
}

/// A line with a filled head at `to` whose size grows with the line width.
fn arrow<P: Pixel>(canvas: &mut Image<P>, from: (f32, f32), to: (f32, f32), width: f32, color: P) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    if length < 1.0 {
        return stroke(canvas, &[from], width, color);
    }
    let head = (width * 4.0).max(12.0).min(length);
    let (ux, uy) = (dx / length, dy / length);
    let base = (to.0 - ux * head, to.1 - uy * head);
    let half = head * 0.6;
    stroke(canvas, &[from, base], width, color);
    let wings = [
        to,
        (base.0 - uy * half, base.1 + ux * half),
        (base.0 + uy * half, base.1 - ux * half),
    ];
    draw_polygon_mut(canvas, &wings.map(vertex), color);
}

/// A polyline `width` pixels wide with round joins and ends.
fn stroke<P: Pixel>(canvas: &mut Image<P>, points: &[(f32, f32)], width: f32, color: P) {
    let radius = width / 2.0;
    for pair in points.windows(2) {
        let ((x1, y1), (x2, y2)) = (pair[0], pair[1]);
        let length = (x2 - x1).hypot(y2 - y1);
        if length < 0.5 {
            continue;
        }
        let (nx, ny) = (-(y2 - y1) / length * radius, (x2 - x1) / length * radius);
        let quad = [
            (x1 + nx, y1 + ny),
            (x2 + nx, y2 + ny),
            (x2 - nx, y2 - ny),
            (x1 - nx, y1 - ny),
        ];
        draw_polygon_mut(canvas, &quad.map(vertex), color);
    }
    for &(x, y) in points {
        let center = (x.round() as i32, y.round() as i32);
        draw_filled_circle_mut(canvas, center, radius.floor() as i32, color);
    }
}

fn vertex((x, y): (f32, f32)) -> Vertex<i32> {
    Vertex::new(x.round() as i32, y.round() as i32)
}
