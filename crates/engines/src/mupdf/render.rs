use super::document::Document;
use super::failed;
use crate::image::{self, options::Encoding};
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionValues, PageRange};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Writes the chosen pages of `input` into `folder` as `to`, one file per page.
pub(super) async fn pages(
    ctx: &JobContext,
    input: &Path,
    to: Format,
    options: &OptionValues,
    folder: &Path,
) -> Result<Vec<(u32, PathBuf)>, OpError> {
    let (document, count) = Document::open(ctx, input).await?;
    let pages = chosen_pages(options.text(super::PAGES), count)?;
    let dpi = options
        .text(super::DPI)
        .and_then(|dpi| dpi.parse().ok())
        .unwrap_or(super::DEFAULT_DPI);
    let mut written = Vec::with_capacity(pages.len());
    for (index, &page) in pages.iter().enumerate() {
        let path = page_file(ctx, &document, page, to, dpi, folder).await?;
        written.push((page, path));
        ctx.progress((index + 1) as f32 / pages.len() as f32, None);
    }
    Ok(written)
}

/// Writes the text of every page of `input` to `output`.
pub(super) async fn text(ctx: &JobContext, input: &Path, output: &Path) -> Result<(), OpError> {
    let (document, _) = Document::open(ctx, input).await?;
    let args = vec![
        "-F".into(),
        "txt".into(),
        "-o".into(),
        output.into(),
        input.into(),
    ];
    document.run("draw", args, None).await
}

/// Writes `input` to `output` as XHTML with images inlined; fails when no page has text.
pub(super) async fn html(ctx: &JobContext, input: &Path, output: &Path) -> Result<(), OpError> {
    let (document, _) = Document::open(ctx, input).await?;
    let args = vec![
        "-F".into(),
        "xhtml".into(),
        "-o".into(),
        output.into(),
        input.into(),
    ];
    document.run("draw", args, None).await?;
    if has_text(&tokio::fs::read_to_string(output).await?) {
        Ok(())
    } else {
        Err(OpError::InvalidOptions(
            "This PDF has no text to convert. It is probably a scanned document; convert it to JPG or PNG instead.".into(),
        ))
    }
}

/// True when the body of `xhtml` has any text outside its tags.
fn has_text(xhtml: &str) -> bool {
    let body = xhtml.find("<body").map_or(xhtml, |start| &xhtml[start..]);
    let mut in_tag = false;
    body.chars().any(|c| match c {
        '<' => {
            in_tag = true;
            false
        }
        '>' => {
            in_tag = false;
            false
        }
        c => !in_tag && !c.is_whitespace(),
    })
}

/// Renders `page` to PNG, fitting it in a `size` by `size` pixel box.
pub(super) async fn fit_png(
    document: &Document<'_>,
    page: u32,
    size: u32,
    output: &Path,
) -> Result<(), OpError> {
    let size = size.to_string();
    let args = vec![
        "-F".into(),
        "png".into(),
        "-w".into(),
        size.clone().into(),
        "-h".into(),
        size.into(),
        "-o".into(),
        output.into(),
        document.path().into(),
        page.to_string().into(),
    ];
    document.run("draw", args, None).await
}

async fn page_file(
    ctx: &JobContext,
    document: &Document<'_>,
    page: u32,
    to: Format,
    dpi: u32,
    folder: &Path,
) -> Result<PathBuf, OpError> {
    let rendered = if to == Format::Svg {
        Format::Svg
    } else {
        Format::Png
    };
    let path = folder.join(format!("{page}.{}", rendered.extensions()[0]));
    let mut args: Vec<OsString> = vec!["-F".into(), rendered.extensions()[0].into()];
    if rendered == Format::Png {
        args.extend(["-r".into(), dpi.to_string().into()]);
    }
    args.extend(["-o".into(), path.clone().into()]);
    args.extend([document.path().into(), page.to_string().into()]);
    document.run("draw", args, None).await?;
    if to == rendered {
        return Ok(path);
    }
    let encoding = Encoding::new(&OptionValues::default(), to, ctx.settings());
    let png = path.clone();
    let work =
        tokio::task::spawn_blocking(move || image::convert(&png, Format::Png, to, &encoding));
    let bytes = work.await.map_err(failed)??;
    let converted = path.with_extension(to.extensions()[0]);
    tokio::fs::write(&converted, bytes).await?;
    tokio::fs::remove_file(&path).await?;
    Ok(converted)
}

/// The pages `ranges` selects in a document of `count` pages, in order, each once.
fn chosen_pages(ranges: Option<&str>, count: u32) -> Result<Vec<u32>, OpError> {
    let ranges = ranges.and_then(PageRange::parse_list).unwrap_or_else(|| {
        vec![PageRange {
            start: 1,
            end: None,
        }]
    });
    let mut pages: Vec<u32> = ranges.iter().flat_map(|range| range.pages(count)).collect();
    pages.sort_unstable();
    pages.dedup();
    if pages.is_empty() {
        return Err(super::no_pages(count));
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::{chosen_pages, has_text};

    #[test]
    fn chosen_pages_are_sorted_unique_and_inside_the_document() {
        assert_eq!(chosen_pages(Some("3, 1-2, 2"), 5).unwrap(), [1, 2, 3]);
        assert_eq!(chosen_pages(None, 3).unwrap(), [1, 2, 3]);
        assert_eq!(chosen_pages(Some("2-end"), 3).unwrap(), [2, 3]);
        assert!(chosen_pages(Some("7-9"), 3).is_err());
    }

    #[test]
    fn has_text_ignores_tags_head_and_whitespace() {
        let head = "<html><head><style>p{white-space:pre-wrap}</style></head>";
        let image = format!("{head}<body>\n<p><img src=\"data:x\"/></p>\n</body></html>");
        assert!(!has_text(&image));
        assert!(has_text(&format!("{head}<body><p>Hi</p></body></html>")));
    }
}
