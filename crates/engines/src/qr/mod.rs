//! Read QR code: decodes every QR code and barcode in an image into text.
use crate::image::{RASTER, blocking, decode, pixels};
use async_trait::async_trait;
use image::{DynamicImage, Rgb};
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionValues, Registry,
};
use rxing::{RXingResult, helpers};
use std::cmp::Ordering;
use std::sync::Arc;
const NO_CODE: &str =
    "No QR code or barcode was found in this image. Try a sharper, larger picture of the code.";
pub(crate) fn register(registry: &mut Registry) {
    registry.register(Arc::new(ReadQr::new()));
}
struct ReadQr {
    descriptor: OperationDescriptor,
}
impl ReadQr {
    fn new() -> Self {
        Self {
            descriptor: OperationDescriptor {
                id: "image.qr".into(),
                group: OperationGroup::Tools,
                label: "Read QR code".into(),
                icon: "ScanQrCode".into(),
                description: String::new(),
                options: Vec::new(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            }
            .described("Read the QR code in a picture and show its text."),
        }
    }
}
#[async_trait]
impl Operation for ReadQr {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }
    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty()
            && files
                .iter()
                .all(|file| file.format.is_some_and(|format| RASTER.contains(&format)))
    }
    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::PerFile
    }
    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        _options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let mut texts = Vec::new();
        for input in inputs {
            let format = input.format.ok_or(OpError::Unsupported)?;
            let path = input.path.clone();
            let codes = blocking(ctx, move || {
                let data = std::fs::read(&path)?;
                Ok(read(decode(&data, &path, format, None)?))
            })
            .await?;
            texts.extend(codes);
        }
        let text = if texts.is_empty() {
            NO_CODE.into()
        } else {
            texts.join("\n\n")
        };
        Ok(JobOutput {
            text: Some(text),
            ..JobOutput::default()
        })
    }
}
/// The text of every code in `image`, top to bottom, then left to right.
fn read(image: DynamicImage) -> Vec<String> {
    let luma = if image.color().has_alpha() {
        DynamicImage::ImageRgb8(pixels::flatten(&image, Rgb([255; 3]))).to_luma8()
    } else {
        image.to_luma8()
    };
    let (width, height) = luma.dimensions();
    let mut codes =
        helpers::detect_multiple_in_luma(luma.into_raw(), width, height).unwrap_or_default();
    codes.sort_by(reading_order);
    codes
        .into_iter()
        .map(|code| code.getText().to_owned())
        .collect()
}
fn reading_order(a: &RXingResult, b: &RXingResult) -> Ordering {
    let (a_top, a_left) = top_left(a);
    let (b_top, b_left) = top_left(b);
    a_top.total_cmp(&b_top).then(a_left.total_cmp(&b_left))
}
fn top_left(code: &RXingResult) -> (f32, f32) {
    let points = code.getPoints();
    let min = |coordinate: fn(&rxing::Point) -> f32| {
        points.iter().map(coordinate).fold(f32::MAX, f32::min)
    };
    (min(|point| point.y), min(|point| point.x))
}
