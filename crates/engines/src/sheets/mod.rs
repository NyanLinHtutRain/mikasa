//! Spreadsheets between XLSX, XLS, ODS, CSV and TSV; text outputs get one file per sheet.
mod book;
mod text;
mod write;

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Part, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionField, OptionValues};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const ENGINE: &str = "sheets";
const WORKBOOKS: [Format; 3] = [Format::Xlsx, Format::Xls, Format::Ods];
const OUTPUTS: [Format; 4] = [Format::Xlsx, Format::Ods, Format::Csv, Format::Tsv];

#[derive(Debug, Clone, PartialEq)]
enum Cell {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Date(NaiveDateTime),
    Time(NaiveTime),
}

struct Sheet {
    name: String,
    rows: Vec<Vec<Cell>>,
}

impl Sheet {
    fn has_values(&self) -> bool {
        self.rows.iter().flatten().any(|cell| *cell != Cell::Empty)
    }
}

/// Same-format rows are left out; CSV input has its own row so only it shows the CSV options.
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    let engine: Arc<dyn ConvertEngine> = Arc::new(SheetsEngine);
    for output in OUTPUTS {
        let mut inputs: Vec<Format> = WORKBOOKS.to_vec();
        inputs.push(Format::Tsv);
        inputs.retain(|input| *input != output);
        table.add(row(inputs, output, &engine, Vec::new()));
        if output != Format::Csv {
            table.add(row(vec![Format::Csv], output, &engine, text::options()));
        }
    }
}

fn row(
    inputs: Vec<Format>,
    output: Format,
    engine: &Arc<dyn ConvertEngine>,
    options: Vec<OptionField>,
) -> ConversionRow {
    ConversionRow {
        inputs,
        output,
        steps: vec![Step {
            engine: engine.clone(),
            to: output,
        }],
        options,
        combine: None,
    }
}

struct SheetsEngine;

#[async_trait]
impl ConvertEngine for SheetsEngine {
    async fn convert(
        &self,
        _ctx: &JobContext,
        input: &Path,
        from: Format,
        to: Format,
        options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let (input, options, output) = (input.to_owned(), options.clone(), output.to_owned());
        blocking(move || {
            let sheets = read(&input, from, &options, true)?;
            match to {
                Format::Xlsx => write::xlsx(&sheets, &output),
                Format::Ods => write::ods(&sheets, &output),
                _ => Err(OpError::Unsupported),
            }
        })
        .await
    }

    fn writes_pages(&self, to: Format) -> bool {
        matches!(to, Format::Csv | Format::Tsv)
    }

    async fn convert_pages(
        &self,
        _ctx: &JobContext,
        input: &Path,
        from: Format,
        to: Format,
        options: &OptionValues,
        folder: &Path,
    ) -> Result<Vec<(Part, PathBuf)>, OpError> {
        let delimiter = match to {
            Format::Csv => b',',
            Format::Tsv => b'\t',
            _ => return Err(OpError::Unsupported),
        };
        let (input, options, folder) = (input.to_owned(), options.clone(), folder.to_owned());
        blocking(move || {
            let sheets = with_values(read(&input, from, &options, false)?);
            let mut parts = Vec::with_capacity(sheets.len());
            for (index, sheet) in sheets.into_iter().enumerate() {
                let path = folder.join(format!("{index}.{}", to.extensions()[0]));
                text::write(&sheet, delimiter, &path)?;
                parts.push((Part::Sheet(sheet.name), path));
            }
            Ok(parts)
        })
        .await
    }
}

/// `typed` reads numbers, dates and booleans out of CSV and TSV text; otherwise text stays as it is.
fn read(
    input: &Path,
    from: Format,
    options: &OptionValues,
    typed: bool,
) -> Result<Vec<Sheet>, OpError> {
    match from {
        Format::Csv | Format::Tsv => text::read(input, from, options, typed),
        _ => book::read(input, from),
    }
}

/// Sheets with at least one value, or only the first sheet when every sheet is empty.
fn with_values(mut sheets: Vec<Sheet>) -> Vec<Sheet> {
    if sheets.iter().any(Sheet::has_values) {
        sheets.retain(Sheet::has_values);
    } else {
        sheets.truncate(1);
    }
    sheets
}

/// ISO 8601 dates, date-times and times such as `2024-03-15`, `2024-03-15 09:30:00` and `09:30:00`.
fn date(text: &str) -> Option<Cell> {
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Some(Cell::Date(date.and_time(NaiveTime::MIN)));
    }
    for pattern in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f"] {
        if let Ok(value) = NaiveDateTime::parse_from_str(text, pattern) {
            return Some(Cell::Date(value));
        }
    }
    NaiveTime::parse_from_str(text, "%H:%M:%S%.f")
        .ok()
        .map(Cell::Time)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, OpError> + Send + 'static,
) -> Result<T, OpError> {
    tokio::task::spawn_blocking(work).await.map_err(failed)?
}

fn failed(details: impl ToString) -> OpError {
    OpError::EngineFailed {
        engine: ENGINE.into(),
        details: details.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(name: &str, rows: Vec<Vec<Cell>>) -> Sheet {
        Sheet {
            name: name.into(),
            rows,
        }
    }

    #[test]
    fn iso_dates_and_times_are_recognized() {
        let day = NaiveDate::from_ymd_opt(2024, 3, 15).unwrap();
        let at = |h, m, s| day.and_hms_opt(h, m, s).unwrap();
        assert_eq!(date("2024-03-15"), Some(Cell::Date(at(0, 0, 0))));
        assert_eq!(date("2024-03-15 09:30:00"), Some(Cell::Date(at(9, 30, 0))));
        assert_eq!(date("2024-03-15T09:30:00"), Some(Cell::Date(at(9, 30, 0))));
        let time = NaiveTime::from_hms_opt(9, 30, 5).unwrap();
        assert_eq!(date("09:30:05"), Some(Cell::Time(time)));
        for text in ["15/03/2024", "2024-13-01", "9:30", "March"] {
            assert_eq!(date(text), None, "{text}");
        }
    }

    #[test]
    fn empty_sheets_are_dropped_unless_all_are_empty() {
        let filled = || vec![vec![Cell::Number(1.0)]];
        let empty = || vec![vec![Cell::Empty]];
        let kept = with_values(vec![
            sheet("Empty", empty()),
            sheet("Data", filled()),
            sheet("None", Vec::new()),
        ]);
        let names: Vec<&str> = kept.iter().map(|sheet| sheet.name.as_str()).collect();
        assert_eq!(names, ["Data"]);
        let kept = with_values(vec![sheet("A", empty()), sheet("B", Vec::new())]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].name, "A");
    }
}
