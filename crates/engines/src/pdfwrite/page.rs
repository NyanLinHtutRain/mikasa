use super::embed::{Color, Embedded};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref};
const IMAGE: Name<'static> = Name(b"Im1");
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSize {
    /// The page is the image's size, one pixel per point.
    Fit,
    A4,
    Letter,
}
impl PageSize {
    pub fn from_choice(choice: Option<&str>) -> Self {
        match choice {
            Some("a4") => PageSize::A4,
            Some("letter") => PageSize::Letter,
            _ => PageSize::Fit,
        }
    }
    /// Portrait width and height in points.
    fn paper(self) -> Option<(f32, f32)> {
        match self {
            PageSize::Fit => None,
            PageSize::A4 => Some((595.276, 841.89)),
            PageSize::Letter => Some((612.0, 792.0)),
        }
    }
}
/// The page size and the `[x, y, width, height]` box the image fills on it, in points.
/// Paper turns landscape for wide images; images shrink to fit it but never grow.
fn layout(size: PageSize, (width, height): (f32, f32)) -> ((f32, f32), [f32; 4]) {
    let Some((short, long)) = size.paper() else {
        return ((width, height), [0.0, 0.0, width, height]);
    };
    let page = if width > height {
        (long, short)
    } else {
        (short, long)
    };
    let scale = (page.0 / width).min(page.1 / height).min(1.0);
    let (shown_width, shown_height) = (width * scale, height * scale);
    let x = (page.0 - shown_width) / 2.0;
    let y = (page.1 - shown_height) / 2.0;
    (page, [x, y, shown_width, shown_height])
}
/// Maps the unit square an image is painted into onto `place`, applying EXIF `orientation`.
fn matrix(orientation: u8, [x, y, width, height]: [f32; 4]) -> [f32; 6] {
    let [a, b, c, d, e, f] = match orientation {
        2 => [-1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        3 => [-1.0, 0.0, 0.0, -1.0, 1.0, 1.0],
        4 => [1.0, 0.0, 0.0, -1.0, 0.0, 1.0],
        5 => [0.0, -1.0, -1.0, 0.0, 1.0, 1.0],
        6 => [0.0, -1.0, 1.0, 0.0, 0.0, 1.0],
        7 => [0.0, 1.0, 1.0, 0.0, 0.0, 0.0],
        8 => [0.0, 1.0, -1.0, 0.0, 1.0, 0.0],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    [
        a * width,
        b * height,
        c * width,
        d * height,
        e * width + x,
        f * height + y,
    ]
}
/// A PDF with one page per image, in order.
pub fn document(images: &[Embedded], size: PageSize) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let mut next = Ref::new(1);
    let catalog = next.bump();
    let tree = next.bump();
    let mut pages = Vec::with_capacity(images.len());
    for image in images {
        let [page_id, content_id, image_id] = [next.bump(), next.bump(), next.bump()];
        pages.push(page_id);
        let (width, height) = image.upright_size();
        let (page_size, place) = layout(size, (width as f32, height as f32));
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, page_size.0, page_size.1));
        page.parent(tree);
        page.contents(content_id);
        page.resources().x_objects().pair(IMAGE, image_id);
        page.finish();
        let mut content = Content::new();
        content.save_state();
        content.transform(matrix(image.orientation, place));
        content.x_object(IMAGE);
        content.restore_state();
        pdf.stream(content_id, &content.finish());
        write_image(&mut pdf, image_id, image, &mut next);
    }
    pdf.catalog(catalog).pages(tree);
    let count = i32::try_from(pages.len()).unwrap_or(i32::MAX);
    pdf.pages(tree).kids(pages).count(count);
    pdf.finish()
}
fn write_image(pdf: &mut Pdf, id: Ref, image: &Embedded, next: &mut Ref) {
    let mask = image.alpha.as_ref().map(|alpha| (next.bump(), alpha));
    let mut object = pdf.image_xobject(id, &image.data);
    object.filter(image.filter);
    object.width(image.width as i32);
    object.height(image.height as i32);
    match image.color {
        Color::Gray => object.color_space().device_gray(),
        Color::Rgb => object.color_space().device_rgb(),
    }
    object.bits_per_component(8);
    if let Some((mask_id, _)) = mask {
        object.s_mask(mask_id);
    }
    object.finish();
    if let Some((mask_id, alpha)) = mask {
        let mut object = pdf.image_xobject(mask_id, alpha);
        object.filter(Filter::FlateDecode);
        object.width(image.width as i32);
        object.height(image.height as i32);
        object.color_space().device_gray();
        object.bits_per_component(8);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn apply(m: [f32; 6], (u, v): (f32, f32)) -> (f32, f32) {
        (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5])
    }
    #[test]
    fn every_orientation_fills_the_box() {
        let place = [10.0, 20.0, 30.0, 40.0];
        let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
        for orientation in 1..=8 {
            let m = matrix(orientation, place);
            let mut mapped: Vec<_> = corners.iter().map(|corner| apply(m, *corner)).collect();
            mapped.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let expected = [(10.0, 20.0), (10.0, 60.0), (40.0, 20.0), (40.0, 60.0)];
            assert_eq!(mapped, expected, "orientation {orientation}");
        }
    }
    #[test]
    fn rotated_photo_top_left_lands_top_right() {
        // Orientation 6 turns the stored image 90° clockwise, so its first pixel shows top right.
        let stored_top_left = (0.0, 1.0);
        let shown = apply(matrix(6, [0.0, 0.0, 30.0, 40.0]), stored_top_left);
        assert_eq!(shown, (30.0, 40.0));
        let mirrored = apply(matrix(2, [0.0, 0.0, 30.0, 40.0]), stored_top_left);
        assert_eq!(mirrored, (30.0, 40.0));
    }
    #[test]
    fn paper_turns_with_the_image_and_never_enlarges_it() {
        let (page, place) = layout(PageSize::Letter, (1584.0, 1224.0));
        assert_eq!(page, (792.0, 612.0));
        assert_eq!(place, [0.0, 0.0, 792.0, 612.0]);
        let (page, place) = layout(PageSize::A4, (100.0, 200.0));
        assert_eq!(page, (595.276, 841.89));
        assert_eq!(place[2..], [100.0, 200.0]);
        let (page, place) = layout(PageSize::Fit, (100.0, 200.0));
        assert_eq!(page, (100.0, 200.0));
        assert_eq!(place, [0.0, 0.0, 100.0, 200.0]);
    }
}
