//! Pages output on macOS: the file becomes DOCX first, then Apple Pages saves it as a Pages file.
use crate::script;
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{EngineId, OptionValues};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
const SCRIPT: &str = include_str!("export.applescript");
/// The AppleScript error when the user has not allowed Mikasa to control Pages.
const NOT_ALLOWED: &str = "-1743";
/// True when Apple Pages is in an Applications folder; always false outside macOS.
pub fn pages_installed() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications"));
    [Some(PathBuf::from("/Applications")), home]
        .into_iter()
        .flatten()
        .any(|apps| apps.join("Pages.app/Contents/MacOS/Pages").is_file())
}
/// Adds Pages output, which exists only on macOS (FEATURES.md CONV-DOC, PLAT-4).
pub(super) fn add_conversions(table: &mut ConversionTable) {
    if cfg!(target_os = "macos") {
        for row in rows(table) {
            table.add(row);
        }
    }
}
/// DOCX straight to Pages, and every row that makes DOCX followed by Pages.
fn rows(table: &ConversionTable) -> Vec<ConversionRow> {
    let engine: Arc<dyn ConvertEngine> = Arc::new(PagesEngine);
    let to_pages = || Step {
        engine: engine.clone(),
        to: Format::Pages,
    };
    let direct = ConversionRow {
        inputs: vec![Format::Docx],
        output: Format::Pages,
        steps: vec![to_pages()],
        options: Vec::new(),
        combine: None,
    };
    let chained = table.rows_to(Format::Docx).map(|row| {
        let steps = row.steps.iter().map(|step| Step {
            engine: step.engine.clone(),
            to: step.to,
        });
        ConversionRow {
            inputs: row.inputs.clone(),
            output: Format::Pages,
            steps: steps.chain([to_pages()]).collect(),
            options: row.options.clone(),
            combine: None,
        }
    });
    std::iter::once(direct).chain(chained).collect()
}
struct PagesEngine;
#[async_trait]
impl ConvertEngine for PagesEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        _from: Format,
        _to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let script = script::write(SCRIPT, ".applescript")?;
        let work = tempfile::tempdir()?;
        let saved = work.path().join("document.pages");
        let args: Vec<OsString> = vec![
            script.path().into(),
            std::path::absolute(input)?.into(),
            saved.clone().into(),
        ];
        let run = ctx.sidecars().run_pages(&args, ctx.cancel_token()).await;
        run.map_err(explain)?;
        let wrote = tokio::fs::metadata(&saved)
            .await
            .is_ok_and(|meta| meta.is_file() && meta.len() > 0);
        if !wrote {
            return Err(failed("Pages finished without saving a file."));
        }
        tokio::fs::copy(&saved, output).await?;
        Ok(())
    }
    fn requires(&self) -> Option<EngineId> {
        Some(EngineId::Pages)
    }
}
/// Turns the macOS Automation refusal into steps the user can follow.
fn explain(error: OpError) -> OpError {
    match error {
        OpError::EngineFailed { details, .. } if details.contains(NOT_ALLOWED) => {
            OpError::InvalidOptions(
                "Mikasa is not allowed to control Pages. Turn on Pages for Mikasa in System Settings > Privacy & Security > Automation, then try again.".into(),
            )
        }
        other => other,
    }
}
fn failed(details: &str) -> OpError {
    OpError::EngineFailed {
        engine: EngineId::Pages.label().into(),
        details: details.into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct ToDocx;
    #[async_trait]
    impl ConvertEngine for ToDocx {
        async fn convert(
            &self,
            _ctx: &JobContext,
            _input: &Path,
            _from: Format,
            _to: Format,
            _options: &OptionValues,
            _output: &Path,
        ) -> Result<(), OpError> {
            Ok(())
        }
    }
    #[test]
    fn docx_goes_straight_to_pages_and_other_inputs_through_docx() {
        let mut table = ConversionTable::default();
        table.add(ConversionRow {
            inputs: vec![Format::Odt, Format::Markdown],
            output: Format::Docx,
            steps: vec![Step {
                engine: Arc::new(ToDocx),
                to: Format::Docx,
            }],
            options: Vec::new(),
            combine: None,
        });
        let rows = rows(&table);
        let chains: Vec<(Vec<Format>, Vec<Format>)> = rows
            .iter()
            .map(|row| {
                let steps = row.steps.iter().map(|step| step.to).collect();
                (row.inputs.clone(), steps)
            })
            .collect();
        assert_eq!(
            chains,
            [
                (vec![Format::Docx], vec![Format::Pages]),
                (
                    vec![Format::Odt, Format::Markdown],
                    vec![Format::Docx, Format::Pages]
                ),
            ]
        );
        assert!(rows.iter().all(|row| row.output == Format::Pages));
        let needs = rows[1].steps.iter().map(|step| step.engine.requires());
        assert_eq!(needs.collect::<Vec<_>>(), [None, Some(EngineId::Pages)]);
    }
    #[test]
    fn a_refused_automation_permission_says_where_to_allow_it() {
        let refused =
            failed("execution error: Not authorized to send Apple events to Pages. (-1743)");
        let OpError::InvalidOptions(message) = explain(refused) else {
            panic!("expected a plain message");
        };
        assert!(message.contains("Automation"), "{message}");
        let other = explain(failed("Pages got an error."));
        assert!(matches!(other, OpError::EngineFailed { .. }));
    }
}
