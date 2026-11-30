use super::failed;
use mikasa_core::errors::OpError;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};
const NAMESPACES: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const RELATIONSHIP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument";
const MASTER: &str = include_str!("master.xml");
const LAYOUT: &str = include_str!("layout.xml");
const THEME: &str = include_str!("theme.xml");
/// The first slide id PowerPoint allows.
const FIRST_SLIDE_ID: usize = 256;
pub(super) struct Slide {
    pub image: PathBuf,
    /// `(x, y, width, height)` of the picture in EMU.
    pub frame: [u64; 4],
}
/// Writes a presentation of `slides`, each a PNG picture, on slides of `size` EMU.
pub(super) fn write(output: &Path, size: (u64, u64), slides: &[Slide]) -> Result<(), OpError> {
    let mut zip = ZipWriter::new(File::create(output)?);
    let xml = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let png = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut part = |name: &str, content: &str| -> Result<(), OpError> {
        zip.start_file(name, xml).map_err(failed)?;
        zip.write_all(content.as_bytes())?;
        Ok(())
    };
    part("[Content_Types].xml", &content_types(slides.len()))?;
    part(
        "_rels/.rels",
        &rels(&[("officeDocument", "ppt/presentation.xml")]),
    )?;
    part("ppt/presentation.xml", &presentation(size, slides.len()))?;
    part(
        "ppt/_rels/presentation.xml.rels",
        &presentation_rels(slides.len()),
    )?;
    part(
        "ppt/slideMasters/slideMaster1.xml",
        &MASTER.replace("{ns}", NAMESPACES),
    )?;
    let master_rels = [
        ("slideLayout", "../slideLayouts/slideLayout1.xml"),
        ("theme", "../theme/theme1.xml"),
    ];
    part(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        &rels(&master_rels),
    )?;
    part(
        "ppt/slideLayouts/slideLayout1.xml",
        &LAYOUT.replace("{ns}", NAMESPACES),
    )?;
    let layout_rels = [("slideMaster", "../slideMasters/slideMaster1.xml")];
    part(
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        &rels(&layout_rels),
    )?;
    part("ppt/theme/theme1.xml", THEME)?;
    for (index, slide) in slides.iter().enumerate() {
        let number = index + 1;
        part(
            &format!("ppt/slides/slide{number}.xml"),
            &slide_xml(number, slide.frame),
        )?;
        let image = format!("../media/image{number}.png");
        let slide_rels = [
            ("slideLayout", "../slideLayouts/slideLayout1.xml"),
            ("image", &image),
        ];
        part(
            &format!("ppt/slides/_rels/slide{number}.xml.rels"),
            &rels(&slide_rels),
        )?;
    }
    for (index, slide) in slides.iter().enumerate() {
        zip.start_file(format!("ppt/media/image{}.png", index + 1), png)
            .map_err(failed)?;
        std::io::copy(&mut File::open(&slide.image)?, &mut zip)?;
    }
    zip.finish().map_err(failed)?;
    Ok(())
}
fn content_types(slides: usize) -> String {
    let slide_parts: Vec<String> = (1..=slides)
        .map(|n| format!("/ppt/slides/slide{n}.xml"))
        .collect();
    let mut parts = vec![
        (
            "/ppt/presentation.xml",
            "presentationml.presentation.main+xml",
        ),
        (
            "/ppt/slideMasters/slideMaster1.xml",
            "presentationml.slideMaster+xml",
        ),
        (
            "/ppt/slideLayouts/slideLayout1.xml",
            "presentationml.slideLayout+xml",
        ),
        ("/ppt/theme/theme1.xml", "theme+xml"),
    ];
    parts.extend(
        slide_parts
            .iter()
            .map(|part| (part.as_str(), "presentationml.slide+xml")),
    );
    let overrides: String = parts
        .iter()
        .map(|(part, kind)| {
            format!(r#"<Override PartName="{part}" ContentType="{CONTENT_TYPE}.{kind}"/>"#)
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>{overrides}</Types>"#
    )
}
/// A relationships part; entry `n` gets the id `rId<n + 1>`.
fn rels(targets: &[(&str, &str)]) -> String {
    let entries: String = targets
        .iter()
        .enumerate()
        .map(|(index, (kind, target))| {
            let id = index + 1;
            format!(
                r#"<Relationship Id="rId{id}" Type="{RELATIONSHIP}/{kind}" Target="{target}"/>"#
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{entries}</Relationships>"#
    )
}
fn presentation_rels(slides: usize) -> String {
    let slide_parts: Vec<String> = (1..=slides)
        .map(|n| format!("slides/slide{n}.xml"))
        .collect();
    let mut targets = vec![
        ("slideMaster", "slideMasters/slideMaster1.xml"),
        ("theme", "theme/theme1.xml"),
    ];
    targets.extend(slide_parts.iter().map(|part| ("slide", part.as_str())));
    rels(&targets)
}
fn presentation((width, height): (u64, u64), slides: usize) -> String {
    let ids: String = (0..slides)
        .map(|index| {
            let (id, rel) = (FIRST_SLIDE_ID + index, index + 3);
            format!(r#"<p:sldId id="{id}" r:id="rId{rel}"/>"#)
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentation {NAMESPACES}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{width}" cy="{height}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#
    )
}
fn slide_xml(number: usize, [x, y, width, height]: [u64; 4]) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sld {NAMESPACES}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:pic><p:nvPicPr><p:cNvPr id="2" name="Page {number}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use zip::ZipArchive;
    #[test]
    fn every_part_is_well_formed_and_slides_point_at_their_image() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("page.png");
        image::RgbImage::new(4, 2).save(&image).unwrap();
        let slide = |frame| Slide {
            image: image.clone(),
            frame,
        };
        let output = dir.path().join("deck.pptx");
        let slides = [slide([0, 0, 2000, 1000]), slide([500, 0, 1000, 1000])];
        write(&output, (2000, 1000), &slides).unwrap();
        let mut archive = ZipArchive::new(File::open(&output).unwrap()).unwrap();
        let names: Vec<String> = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        let (images, parts): (Vec<_>, Vec<_>) = names.iter().partition(|n| n.ends_with(".png"));
        assert_eq!(images.len(), 2);
        for name in parts {
            let mut text = String::new();
            archive
                .by_name(name)
                .unwrap()
                .read_to_string(&mut text)
                .unwrap();
            roxmltree::Document::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let mut rels = String::new();
        let mut entry = archive.by_name("ppt/slides/_rels/slide2.xml.rels").unwrap();
        entry.read_to_string(&mut rels).unwrap();
        assert!(rels.contains(r#"Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image2.png""#));
    }
}
