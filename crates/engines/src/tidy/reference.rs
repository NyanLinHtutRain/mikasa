use super::office::run;
use crate::image::blocking;
use crate::libreoffice::escape;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Writes pandoc's default reference document for `format` into `folder`, set in `font`.
pub(super) async fn write(
    ctx: &JobContext,
    format: Format,
    font: &str,
    folder: &Path,
) -> Result<PathBuf, OpError> {
    let extension = format.extensions()[0];
    let default = folder.join(format!("default.{extension}"));
    // pandoc prints the file as soon as it reads this option, so `--output` comes first.
    let args: Vec<OsString> = vec![
        "--output".into(),
        default.clone().into(),
        "--print-default-data-file".into(),
        format!("reference.{extension}").into(),
    ];
    run(ctx, &args).await?;
    let reference = folder.join(format!("reference.{extension}"));
    let (target, font) = (reference.clone(), font.to_owned());
    blocking(ctx, move || restyle(&default, &target, format, &font)).await?;
    Ok(reference)
}

/// Copies the package at `source` to `target` with `font` in its styles part.
fn restyle(source: &Path, target: &Path, format: Format, font: &str) -> Result<(), OpError> {
    let mut archive = ZipArchive::new(File::open(source)?).map_err(failed)?;
    let mut zip = ZipWriter::new(File::create(target)?);
    let styles = if format == Format::Docx {
        "word/styles.xml"
    } else {
        "styles.xml"
    };
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(failed)?;
        if entry.name().map_err(failed)? != styles {
            zip.raw_copy_file(entry).map_err(failed)?;
            continue;
        }
        let mut xml = String::new();
        entry.read_to_string(&mut xml)?;
        let xml = if format == Format::Docx {
            docx_fonts(&xml, font)
        } else {
            odt_fonts(&xml, font)
        };
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(styles, options).map_err(failed)?;
        zip.write_all(xml.as_bytes())?;
    }
    zip.finish().map_err(failed)?;
    Ok(())
}

/// Replaces the theme fonts of body text and headings; explicit fonts such as code stay.
fn docx_fonts(xml: &str, font: &str) -> String {
    let font = escape(font);
    let fonts = format!(
        "<w:rFonts w:ascii=\"{font}\" w:eastAsia=\"{font}\" w:hAnsi=\"{font}\" w:cs=\"{font}\" />"
    );
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<w:rFonts ") {
        let Some(length) = rest[start..].find("/>") else {
            break;
        };
        let element = &rest[start..start + length + 2];
        out.push_str(&rest[..start]);
        out.push_str(if element.contains("Theme=") {
            &fonts
        } else {
            element
        });
        rest = &rest[start + element.len()..];
    }
    out.push_str(rest);
    out
}

/// Points the serif body and sans heading font faces at `font`.
fn odt_fonts(xml: &str, font: &str) -> String {
    let family = format!(
        "svg:font-family=\"&apos;{}&apos;\"",
        escape(&font.replace('\'', ""))
    );
    xml.replace("svg:font-family=\"'Times New Roman'\"", &family)
        .replace("svg:font-family=\"Arial\"", &family)
}

fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: "pandoc".into(),
        details: details.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docx_theme_fonts_become_the_chosen_font() {
        let xml = "<w:rPr><w:rFonts w:asciiTheme=\"minorHAnsi\" w:hAnsiTheme=\"minorHAnsi\" /><w:sz w:val=\"24\" /></w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" />";
        assert_eq!(
            docx_fonts(xml, "A&B"),
            "<w:rPr><w:rFonts w:ascii=\"A&amp;B\" w:eastAsia=\"A&amp;B\" w:hAnsi=\"A&amp;B\" w:cs=\"A&amp;B\" /><w:sz w:val=\"24\" /></w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" />"
        );
    }

    #[test]
    fn odt_body_and_heading_faces_become_the_chosen_font() {
        let xml = "<style:font-face style:name=\"Times New Roman\" svg:font-family=\"'Times New Roman'\" /><style:font-face style:name=\"Arial\" svg:font-family=\"Arial\" /><style:font-face style:name=\"Courier New\" svg:font-family=\"'Courier New'\" />";
        assert_eq!(
            odt_fonts(xml, "Ann's \"Serif\""),
            "<style:font-face style:name=\"Times New Roman\" svg:font-family=\"&apos;Anns &quot;Serif&quot;&apos;\" /><style:font-face style:name=\"Arial\" svg:font-family=\"&apos;Anns &quot;Serif&quot;&apos;\" /><style:font-face style:name=\"Courier New\" svg:font-family=\"'Courier New'\" />"
        );
    }
}
