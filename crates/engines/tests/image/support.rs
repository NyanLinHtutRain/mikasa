use image::codecs::gif::GifEncoder;
use image::{DynamicImage, Frame, ImageFormat, Rgba, RgbaImage};
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::jobs::{Job, JobEvents, JobRunner, JobStatus};
use mikasa_core::operations::{OptionValue, OptionValues, Registry};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use serde_json::Value;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use webp::{AnimEncoder, AnimFrame, Encoder, WebPConfig};
pub const RASTER: [Format; 6] = [
    Format::Jpg,
    Format::Png,
    Format::Webp,
    Format::Tiff,
    Format::Bmp,
    Format::Gif,
];
struct Finished(UnboundedSender<Job>);
impl JobEvents for Finished {
    fn job_updated(&self, job: &Job) {
        if matches!(
            job.status,
            JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled
        ) {
            let _ = self.0.send(job.clone());
        }
    }
}
/// Runs `convert.<to>` on `input` through the job runner and returns the output path.
pub async fn convert(
    input: &Path,
    to: Format,
    options: OptionValues,
    settings: Settings,
) -> PathBuf {
    run(&[input], to, options, settings).await.remove(0)
}
/// Runs `convert.<to>` on all `inputs` at once and returns every job's outputs, in job order.
pub async fn run(
    inputs: &[&Path],
    to: Format,
    options: OptionValues,
    settings: Settings,
) -> Vec<PathBuf> {
    let operation = format!("convert.{}", to.id());
    jobs(&operation, inputs, options, settings)
        .await
        .into_iter()
        .flat_map(|job| {
            assert_eq!(
                job.status,
                JobStatus::Done,
                "{operation} on {inputs:?}: {:?}",
                job.error
            );
            job.output.unwrap().files
        })
        .collect()
}
/// Runs `operation` on all `inputs` at once and returns the finished jobs, in job order.
pub async fn jobs(
    operation: &str,
    inputs: &[&Path],
    options: OptionValues,
    settings: Settings,
) -> Vec<Job> {
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let (sender, mut finished) = unbounded_channel();
    let runner = JobRunner::new(
        Arc::new(registry),
        Arc::new(Finished(sender)),
        Arc::new(Sidecars::new(PathBuf::new())),
        1,
    );
    let files = inputs.iter().map(|input| inspect(input)).collect();
    let ids = runner
        .start(operation, files, options, Arc::new(settings), None)
        .unwrap();
    let mut jobs = Vec::new();
    for _ in &ids {
        jobs.push(finished.recv().await.unwrap());
    }
    jobs.sort_by_key(|job| job.id.0);
    jobs
}
pub fn edit_options(edit: Value) -> OptionValues {
    options(&[("edit", OptionValue::Edit(edit))])
}

/// Runs the editor tool `operation` with the spec `edit` and returns the output path.
pub async fn edit(operation: &str, input: &Path, edit: Value) -> PathBuf {
    let job = jobs(operation, &[input], edit_options(edit), Settings::default())
        .await
        .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.unwrap().files.remove(0)
}

pub fn options(entries: &[(&str, OptionValue)]) -> OptionValues {
    let mut options = OptionValues::default();
    for (key, value) in entries {
        options.insert(*key, value.clone());
    }
    options
}
/// Pixels that barely compress, so encoded sizes follow quality and scale.
pub fn noise(width: u32, height: u32) -> RgbaImage {
    let mut state: u32 = 0x9e37_79b9;
    RgbaImage::from_fn(width, height, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let [red, green, blue, _] = state.to_le_bytes();
        Rgba([red, green, blue, 255])
    })
}
/// Writes `pixels` to `dir` as `name` in `format`.
pub fn write(dir: &Path, name: &str, format: Format, pixels: &RgbaImage) -> PathBuf {
    let path = dir.join(format!("{name}.{}", format.extensions()[0]));
    fs::write(&path, encode(format, pixels)).unwrap();
    path
}
pub fn encode(format: Format, pixels: &RgbaImage) -> Vec<u8> {
    let image = DynamicImage::ImageRgba8(pixels.clone());
    let image = match format {
        Format::Jpg | Format::Bmp => DynamicImage::ImageRgb8(image.to_rgb8()),
        _ => image,
    };
    if format == Format::Webp {
        let encoder = Encoder::from_rgba(pixels, pixels.width(), pixels.height());
        return encoder.encode_lossless().to_vec();
    }
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), image_format(format))
        .unwrap();
    bytes
}
pub fn animated_gif(dir: &Path, frames: &[RgbaImage]) -> PathBuf {
    let path = dir.join("animated.gif");
    let mut bytes = Vec::new();
    GifEncoder::new(&mut bytes)
        .encode_frames(frames.iter().map(|pixels| Frame::new(pixels.clone())))
        .unwrap();
    fs::write(&path, bytes).unwrap();
    path
}
pub fn animated_webp(dir: &Path, frames: &[RgbaImage]) -> PathBuf {
    let path = dir.join("animated.webp");
    let config = WebPConfig::new().unwrap();
    let (width, height) = frames[0].dimensions();
    let mut encoder = AnimEncoder::new(width, height, &config);
    for (index, pixels) in frames.iter().enumerate() {
        let timestamp = i32::try_from(index).unwrap() * 100;
        encoder.add_frame(AnimFrame::from_rgba(pixels, width, height, timestamp));
    }
    fs::write(&path, &*encoder.encode()).unwrap();
    path
}
/// Decodes an output file to RGBA pixels.
pub fn decode(path: &Path, format: Format) -> RgbaImage {
    let data = fs::read(path).unwrap();
    if format == Format::Webp {
        return webp::Decoder::new(&data)
            .decode()
            .unwrap()
            .to_image()
            .to_rgba8();
    }
    image::load_from_memory_with_format(&data, image_format(format))
        .unwrap()
        .to_rgba8()
}
fn image_format(format: Format) -> ImageFormat {
    ImageFormat::from_extension(format.extensions()[0]).unwrap()
}
/// True when every channel is within `tolerance` of `expected`.
pub fn near(actual: [u8; 4], expected: [u8; 4], tolerance: u8) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) <= tolerance)
}
