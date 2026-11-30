mod layout;

use super::resize::scale_to;
use super::{blocking, encode, load};
use crate::image::options::{field, select};
use crate::image::{RASTER, pixels};
use async_trait::async_trait;
use image::{DynamicImage, Rgba, RgbaImage, imageops};
use layout::{Layout, Plan, plan};
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionField, OptionKind,
    OptionValue, OptionValues,
};
use mikasa_core::output::Naming;

const LAYOUT: &str = "layout";
const GRID: &str = "grid";
const ROW: &str = "row";
const COLUMN: &str = "column";
const SPACING: &str = "spacing";
const BACKGROUND: &str = "background";
const FORMAT: &str = "outputFormat";
const ORDER: &str = "order";
const MAX_SPACING: f64 = 1000.0;

/// Joins several images into one, in the order the user chose.
pub(super) struct Collage {
    descriptor: OperationDescriptor,
}

impl Collage {
    pub(super) fn new() -> Self {
        Self {
            descriptor: OperationDescriptor {
                id: "image.collage".into(),
                group: OperationGroup::Tools,
                label: "Collage".into(),
                icon: "LayoutGrid".into(),
                options: fields(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            },
        }
    }
}

fn fields() -> Vec<OptionField> {
    let layouts = [(GRID, "Grid"), (ROW, "Row"), (COLUMN, "Column")];
    let formats = RASTER.map(|format| (format.id(), format.label()));
    let spacing = OptionKind::Number {
        min: Some(0.0),
        max: Some(MAX_SPACING),
        step: 1.0,
        unit: Some("px".into()),
    };
    vec![
        select(LAYOUT, "Layout", &layouts, GRID),
        field(SPACING, "Spacing", spacing, Some(OptionValue::Number(16.0))),
        field(
            BACKGROUND,
            "Background color",
            OptionKind::Color,
            Some(OptionValue::Text("#ffffff".into())),
        ),
        select(FORMAT, "Output format", &formats, Format::Png.id()),
        field(ORDER, "Order", OptionKind::Order, None),
    ]
}

#[async_trait]
impl Operation for Collage {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        files.len() > 1
            && files
                .iter()
                .all(|file| file.format.is_some_and(|format| RASTER.contains(&format)))
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::Combined
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let ordered = ordered(inputs, options)?;
        let mut images = Vec::with_capacity(ordered.len());
        for (done, input) in ordered.iter().enumerate() {
            let format = input
                .format
                .filter(|format| RASTER.contains(format))
                .ok_or(OpError::Unsupported)?;
            images.push(load(ctx, input, format).await?.image);
            ctx.progress(done as f32 / ordered.len() as f32, None);
        }
        let layout = match options.text(LAYOUT) {
            Some(ROW) => Layout::Row,
            Some(COLUMN) => Layout::Column,
            _ => Layout::Grid,
        };
        let spacing = options
            .number(SPACING)
            .unwrap_or(0.0)
            .clamp(0.0, MAX_SPACING) as u32;
        let [red, green, blue] = options
            .text(BACKGROUND)
            .and_then(pixels::parse_color)
            .map_or([255; 3], |color| color.0);
        let background = Rgba([red, green, blue, 255]);
        let to = options
            .text(FORMAT)
            .and_then(|id| RASTER.into_iter().find(|format| format.id() == id))
            .unwrap_or(Format::Png);
        let quality = ctx.settings().image_quality;
        let bytes = blocking(ctx, move || {
            let sizes: Vec<_> = images.iter().map(|i| (i.width(), i.height())).collect();
            let plan = plan(&sizes, layout, spacing)?;
            let canvas = compose(&images, &plan, background);
            encode(DynamicImage::ImageRgba8(canvas), to, quality, None)
        })
        .await?;
        let naming = Naming::Combined {
            suffix: "collage",
            format: to,
        };
        let planned = ctx.planner().plan(&ordered[0].path, naming)?;
        tokio::fs::write(planned.path(), &bytes).await?;
        Ok(JobOutput {
            files: vec![ctx.planner().commit(planned)?],
            ..JobOutput::default()
        })
    }
}

/// `inputs` in the order the Order option lists them.
fn ordered<'a>(
    inputs: &'a [FileInfo],
    options: &OptionValues,
) -> Result<Vec<&'a FileInfo>, OpError> {
    let order: Vec<usize> = match options.get(ORDER) {
        Some(OptionValue::Order(order)) => order.iter().map(|&index| index as usize).collect(),
        _ => (0..inputs.len()).collect(),
    };
    let mut sorted = order.clone();
    sorted.sort_unstable();
    if !sorted.iter().copied().eq(0..inputs.len()) {
        return Err(OpError::InvalidOptions(
            "The order must list each image exactly once.".into(),
        ));
    }
    Ok(order.into_iter().map(|index| &inputs[index]).collect())
}

fn compose(images: &[DynamicImage], plan: &Plan, background: Rgba<u8>) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(plan.width, plan.height, background);
    for (image, tile) in images.iter().zip(&plan.tiles) {
        let scaled = scale_to(image, tile.width, tile.height).to_rgba8();
        imageops::overlay(&mut canvas, &scaled, i64::from(tile.x), i64::from(tile.y));
    }
    canvas
}
