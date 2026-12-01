//! The PDF backend: a mutool script reads and writes the Info dictionary and the XMP packet.
use super::changes::{AUTHOR, Changes, DESCRIPTION, KEYWORDS, TITLE};
use super::failed;
use super::group::{Group, table};
use super::xmp::{self, Property};
use crate::mupdf::Document;
use crate::script;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use serde::{Deserialize, Serialize};
use std::path::Path;

const SCRIPT: &str = include_str!("pdf.js");

/// The option fields a PDF edit uses.
pub const FIELDS: [&str; 4] = [TITLE, AUTHOR, DESCRIPTION, KEYWORDS];

/// What the script reads: Info entries in file order and the raw XMP packet.
#[derive(Deserialize)]
struct Stored {
    info: Vec<(String, String)>,
    xmp: Option<String>,
}

#[derive(Serialize)]
struct Edit<'a> {
    info: Vec<(&'static str, &'a str)>,
    xmp: Option<String>,
}

/// The Info entries and XMP properties of `input` as `Group: Field` rows.
pub async fn view(ctx: &JobContext, input: &Path) -> Result<Vec<(String, String)>, OpError> {
    let (_, stored) = read(ctx, input).await?;
    let info = stored.info.into_iter().map(|(key, value)| {
        let value = pdf_date(&value).unwrap_or(value);
        (info_group(&key), info_name(key), value)
    });
    let xmp = stored.xmp.as_deref().map(xmp::properties);
    let xmp = xmp
        .into_iter()
        .flatten()
        .map(|(name, value)| (xmp_group(&name), name, value));
    Ok(table(info.chain(xmp).collect()))
}

/// Copies `input` to `output` with Title, Author, Subject and Keywords set in Info and in the XMP packet.
pub async fn edit(
    ctx: &JobContext,
    input: &Path,
    changes: &Changes,
    output: &Path,
) -> Result<(), OpError> {
    let (document, stored) = read(ctx, input).await?;
    let fields = [
        ("Title", Property::Title, &changes.title),
        ("Author", Property::Creator, &changes.author),
        ("Subject", Property::Description, &changes.description),
        ("Keywords", Property::Keywords, &changes.keywords),
    ];
    let mut info = Vec::new();
    let mut properties = Vec::new();
    for (key, property, value) in fields {
        if let Some(value) = value {
            info.push((key, value.as_str()));
            properties.push((property, value.clone()));
        }
    }
    if let Some(keywords) = &changes.keywords {
        properties.push((Property::Subject, keywords.clone()));
    }
    let xmp = stored
        .xmp
        .and_then(|packet| xmp::edit(&packet, &properties));
    let edit = Edit { info, xmp };
    let json = serde_json::to_string(&edit).map_err(failed)?;
    let file = script::write(&json, ".json")?;
    run(&document, "edit", output, file.path(), None).await
}

/// Copies `input` to `output` without Info, XMP packets or page thumbnails.
pub async fn remove(ctx: &JobContext, input: &Path, output: &Path) -> Result<(), OpError> {
    let (document, _) = Document::open(ctx, input).await?;
    run(&document, "remove", output, Path::new(""), None).await
}

async fn read<'a>(ctx: &'a JobContext, input: &'a Path) -> Result<(Document<'a>, Stored), OpError> {
    let (document, _) = Document::open(ctx, input).await?;
    let mut printed = String::new();
    let mut on_line = |line: &str| printed.push_str(line);
    let none = Path::new("");
    run(&document, "read", none, none, Some(&mut on_line)).await?;
    let stored = serde_json::from_str(&printed).map_err(failed)?;
    Ok((document, stored))
}

async fn run(
    document: &Document<'_>,
    action: &str,
    output: &Path,
    edit: &Path,
    on_line: Option<&mut (dyn FnMut(&str) + Send)>,
) -> Result<(), OpError> {
    let script = script::write(SCRIPT, ".js")?;
    let args = vec![action.into(), output.into(), edit.into()];
    document.run_script(script.path(), args, on_line).await
}

fn info_group(key: &str) -> Group {
    match key {
        "Author" => Group::Author,
        "CreationDate" | "ModDate" => Group::Dates,
        "Creator" | "Producer" => Group::Software,
        _ => Group::Description,
    }
}

fn info_name(key: String) -> String {
    match key.as_str() {
        "CreationDate" => "Created".into(),
        "ModDate" => "Modified".into(),
        _ => key,
    }
}

fn xmp_group(name: &str) -> Group {
    let local = name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase();
    match local.as_str() {
        "creatortool" | "producer" => Group::Software,
        "creator" | "rights" | "author" => Group::Author,
        local if local.contains("date") => Group::Dates,
        _ => Group::Description,
    }
}

/// `D:20240531143000+02'00'` as `2024-05-31 14:30:00 +02:00`; `None` for text that is not a PDF date.
fn pdf_date(text: &str) -> Option<String> {
    let rest = text.strip_prefix("D:")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if !(4..=14).contains(&digits) || digits % 2 == 1 {
        return None;
    }
    let (stamp, zone) = rest.split_at(digits);
    let mut out = stamp[..4].to_string();
    let separators = [(4, '-'), (6, '-'), (8, ' '), (10, ':'), (12, ':')];
    for (two, separator) in separators
        .iter()
        .map_while(|(at, s)| Some((stamp.get(*at..at + 2)?, *s)))
    {
        out.push(separator);
        out.push_str(two);
    }
    let zone = zone.replace('\'', "");
    match zone.as_bytes() {
        [] => {}
        [b'Z', ..] => out.push_str(" UTC"),
        [b'+' | b'-', _, _] => out.push_str(&format!(" {zone}:00")),
        [b'+' | b'-', _, _, _, _] => out.push_str(&format!(" {}:{}", &zone[..3], &zone[3..])),
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_dates_read_as_plain_dates() {
        assert_eq!(
            pdf_date("D:20240531143000+02'00'").as_deref(),
            Some("2024-05-31 14:30:00 +02:00")
        );
        assert_eq!(
            pdf_date("D:20240531143000Z").as_deref(),
            Some("2024-05-31 14:30:00 UTC")
        );
        assert_eq!(pdf_date("D:202405").as_deref(), Some("2024-05"));
        assert_eq!(
            pdf_date("D:20240531-05").as_deref(),
            Some("2024-05-31 -05:00")
        );
        assert_eq!(pdf_date("Report"), None);
        assert_eq!(pdf_date("D:2024053"), None);
    }

    #[test]
    fn fields_sort_into_groups() {
        assert!(info_group("Producer") == Group::Software);
        assert!(info_group("ModDate") == Group::Dates);
        assert!(xmp_group("xmp:CreatorTool") == Group::Software);
        assert!(xmp_group("dc:creator") == Group::Author);
        assert!(xmp_group("xmp:ModifyDate") == Group::Dates);
        assert!(xmp_group("pdfaid:part") == Group::Description);
    }
}
