use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;

use crate::catalog::Format;
use crate::errors::OpError;
use crate::jobs::JobContext;
use crate::operations::{EngineId, OptionField, OptionValues};

/// One file of a conversion that writes several, named after its page or sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Page(u32),
    Sheet(String),
}
/// An engine that turns one file into another format, writing exactly to `output`.
#[async_trait]
pub trait ConvertEngine: Send + Sync {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        from: Format,
        to: Format,
        options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError>;

    /// The user-installed engine this needs, so the grid can show an install note when it is missing.
    fn requires(&self) -> Option<EngineId> {
        None
    }
    /// A sentence shown with the job's result, such as a warning that the output is best effort.
    fn note(&self, _to: Format) -> Option<&'static str> {
        None
    }
    /// True when converting to `to` writes one file per page or sheet through `convert_pages`.
    fn writes_pages(&self, _to: Format) -> bool {
        false
    }

    /// Writes one file per page or sheet into `folder` and returns each part with its file, in order.
    async fn convert_pages(
        &self,
        _ctx: &JobContext,
        _input: &Path,
        _from: Format,
        _to: Format,
        _options: &OptionValues,
        _folder: &Path,
    ) -> Result<Vec<(Part, PathBuf)>, OpError> {
        Err(OpError::Unsupported)
    }
}

/// An engine that joins several files, in order, into one file written exactly to `output`.
#[async_trait]
pub trait CombineEngine: Send + Sync {
    async fn combine(
        &self,
        ctx: &JobContext,
        inputs: &[(PathBuf, Format)],
        to: Format,
        options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError>;
}
pub struct Step {
    pub engine: Arc<dyn ConvertEngine>,
    pub to: Format,
}

/// Converts any of `inputs` to `output` by running `steps` in order.
pub struct ConversionRow {
    pub inputs: Vec<Format>,
    pub output: Format,
    /// The last step's `to` is `output`; earlier steps write intermediate formats.
    pub steps: Vec<Step>,
    pub options: Vec<OptionField>,
    /// Joins several inputs of this row straight into one `output`, when the engine can.
    pub combine: Option<Arc<dyn CombineEngine>>,
}

/// Every conversion Mikasa can do; engines add their rows at startup.
#[derive(Default)]
pub struct ConversionTable {
    rows: Vec<ConversionRow>,
}

impl ConversionTable {
    pub fn add(&mut self, row: ConversionRow) {
        debug_assert_eq!(row.steps.last().map(|step| step.to), Some(row.output));
        self.rows.push(row);
    }

    /// The first registered row that converts `from` to `to`.
    pub fn route(&self, from: Format, to: Format) -> Option<&ConversionRow> {
        self.rows
            .iter()
            .find(|row| row.output == to && row.inputs.contains(&from))
    }

    /// Output formats in the order their first row was added.
    pub fn outputs(&self) -> Vec<Format> {
        let mut outputs = Vec::new();
        for row in &self.rows {
            if !outputs.contains(&row.output) {
                outputs.push(row.output);
            }
        }
        outputs
    }

    pub fn rows_to(&self, output: Format) -> impl Iterator<Item = &ConversionRow> {
        self.rows.iter().filter(move |row| row.output == output)
    }
}
