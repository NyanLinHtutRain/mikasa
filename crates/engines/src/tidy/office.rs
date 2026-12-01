use super::{reference, text};
use crate::image::blocking;
use crate::pandoc::MEDIA_FILTER;
use crate::script;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::sidecar::Tool;
use std::ffi::OsString;
use std::fs;
use std::path::Path;

const NOTES_FILTER: &str = include_str!("notes.lua");

/// Reads `input` to HTML with pandoc, cleans it and writes it back, using `font` when set.
pub(super) async fn tidy(
    ctx: &JobContext,
    input: &Path,
    format: Format,
    font: Option<&str>,
    output: &Path,
) -> Result<(), OpError> {
    let staging = tempfile::tempdir()?;
    let (messy, clean) = (
        staging.path().join("messy.html"),
        staging.path().join("clean.html"),
    );
    let notes = script::write(NOTES_FILTER, ".lua")?;
    let media = script::write(MEDIA_FILTER, ".lua")?;
    let mut args = pandoc_args(format.id(), "html", &[notes.path()], &messy);
    args.extend(["--".into(), input.into()]);
    run(ctx, &args).await?;
    ctx.progress(0.5, None);
    let (source, target) = (messy.clone(), clean.clone());
    blocking(ctx, move || {
        let html = String::from_utf8_lossy(&fs::read(&source)?).into_owned();
        Ok(fs::write(target, text::fragment(&html))?)
    })
    .await?;
    let mut args = pandoc_args("html", format.id(), &[notes.path(), media.path()], output);
    if let Some(font) = font.filter(|font| !font.trim().is_empty()) {
        let path = reference::write(ctx, format, font.trim(), staging.path()).await?;
        args.extend(["--reference-doc".into(), path.into()]);
    }
    args.extend(["--".into(), clean.into()]);
    run(ctx, &args).await
}

fn pandoc_args(from: &str, to: &str, filters: &[&Path], output: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--sandbox".into(),
        format!("--from={from}").into(),
        format!("--to={to}").into(),
    ];
    for filter in filters {
        args.extend(["--lua-filter".into(), filter.into()]);
    }
    args.extend(["--output".into(), output.into()]);
    args
}

pub(super) async fn run(ctx: &JobContext, args: &[OsString]) -> Result<(), OpError> {
    ctx.sidecars()
        .run(Tool::Pandoc, args, ctx.cancel_token(), None)
        .await
}
