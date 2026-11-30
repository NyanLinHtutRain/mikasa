mod common;
#[path = "common/jobs.rs"]
mod jobs;
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::OptionValues;
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Tool;
use std::fs::{self, File};
use std::io::Read;
use std::process::Command;
use zip::ZipArchive;
fn entry(archive: &mut ZipArchive<File>, name: &str) -> String {
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}
/// The `name` attribute values of every `tag` element in `xml`.
fn attributes(xml: &str, tag: &str, name: &str) -> Vec<String> {
    let document = roxmltree::Document::parse(xml).unwrap();
    document
        .descendants()
        .filter(|node| node.tag_name().name() == tag)
        .filter_map(|node| node.attribute(name).map(String::from))
        .collect()
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn pdf_to_pptx_has_one_picture_slide_per_page() {
    let dir = tempfile::tempdir().unwrap();
    let (_bin, sidecars) = common::sidecars(&[Tool::Mutool]);
    let mut args = vec!["create".to_string(), "-o".into(), "doc.pdf".into()];
    for (page, size) in [(1, "200 100"), (2, "200 100"), (3, "100 100")] {
        let name = format!("p{page}.txt");
        fs::write(dir.path().join(&name), format!("%%MediaBox 0 0 {size}\n")).unwrap();
        args.push(name);
    }
    let status = Command::new(sidecars.path(Tool::Mutool))
        .args(&args)
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let pdf = dir.path().join("doc.pdf");
    let settings = Settings::default();
    let options = OptionValues::default();
    let mut jobs = jobs::run(sidecars, "convert.pptx", &[&pdf], options, settings).await;
    let job = jobs.remove(0);
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let output = job.output.unwrap().files;
    assert_eq!(output, [dir.path().join("doc.pptx")]);
    assert_eq!(inspect(&output[0]).format, Some(Format::Pptx));
    let mut archive = ZipArchive::new(File::open(&output[0]).unwrap()).unwrap();
    let names: Vec<String> = archive
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    let count = |prefix: &str, suffix: &str| {
        let matching = names
            .iter()
            .filter(|n| n.starts_with(prefix) && n.ends_with(suffix));
        matching.count()
    };
    assert_eq!(count("ppt/slides/slide", ".xml"), 3);
    assert_eq!(count("ppt/media/image", ".png"), 3);
    let presentation = entry(&mut archive, "ppt/presentation.xml");
    assert_eq!(attributes(&presentation, "sldId", "id").len(), 3);
    let width: u64 = attributes(&presentation, "sldSz", "cx")[0].parse().unwrap();
    let height: u64 = attributes(&presentation, "sldSz", "cy")[0].parse().unwrap();
    assert!(width.abs_diff(2 * height) < 10_000, "{width} x {height}");
    let square = entry(&mut archive, "ppt/slides/slide3.xml");
    let x: u64 = attributes(&square, "off", "x")[0].parse().unwrap();
    assert!(x.abs_diff(height / 2) < 10_000, "{x}");
    let mut image = Vec::new();
    archive
        .by_name("ppt/media/image1.png")
        .unwrap()
        .read_to_end(&mut image)
        .unwrap();
    let image = image::load_from_memory(&image).unwrap();
    assert_eq!((image.width(), image.height()), (556, 278));
}
