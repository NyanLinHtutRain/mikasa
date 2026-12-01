#[path = "sheets/fixtures.rs"]
mod fixtures;
#[path = "common/jobs.rs"]
mod jobs;

use calamine::{Data, Reader, open_workbook_auto};
use fixtures::{HEADER, ROWS};
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::jobs::{Job, JobStatus};
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use std::fs;
use std::path::{Path, PathBuf};

const INPUTS: [Format; 5] = [
    Format::Xlsx,
    Format::Xls,
    Format::Ods,
    Format::Csv,
    Format::Tsv,
];
const OUTPUTS: [Format; 4] = [Format::Xlsx, Format::Ods, Format::Csv, Format::Tsv];

async fn convert(input: &Path, to: Format, options: OptionValues) -> Job {
    let bin = tempfile::tempdir().unwrap();
    let sidecars = Sidecars::new(bin.path().to_path_buf());
    let operation = format!("convert.{}", to.id());
    let settings = Settings::default();
    jobs::run(sidecars, &operation, &[input], options, settings)
        .await
        .remove(0)
}

fn files(job: Job) -> Vec<PathBuf> {
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.unwrap().files
}

fn write_input(dir: &Path, format: Format) -> PathBuf {
    let path = dir.join(format!("book.{}", format.extensions()[0]));
    match format {
        Format::Xlsx => fixtures::xlsx(&path),
        Format::Xls => fixtures::xls(&path),
        Format::Ods => fixtures::ods(&path),
        Format::Csv => fixtures::csv(&path, ','),
        Format::Tsv => fixtures::csv(&path, '\t'),
        _ => unreachable!(),
    }
    assert_eq!(inspect(&path).format, Some(format));
    path
}

/// The first sheet's cells as text; numbers and dates must be real number and date cells.
fn workbook_cells(path: &Path) -> Vec<Vec<String>> {
    let mut book = open_workbook_auto(path).unwrap();
    let range = book.worksheet_range_at(0).unwrap().unwrap();
    let rows: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(text).collect())
        .collect();
    for row in range.rows().skip(1) {
        assert!(matches!(row[1], Data::Float(_) | Data::Int(_)), "{row:?}");
        assert!(matches!(row[2], Data::Float(_) | Data::Int(_)), "{row:?}");
        assert!(
            matches!(row[3], Data::DateTime(_) | Data::DateTimeIso(_)),
            "{row:?}"
        );
    }
    rows
}

fn text(data: &Data) -> String {
    match data {
        Data::DateTime(value) => value.as_datetime().unwrap().date().to_string(),
        Data::DateTimeIso(value) => value.trim_end_matches("T00:00:00").to_owned(),
        other => other.to_string(),
    }
}

fn text_cells(path: &Path, delimiter: u8) -> Vec<Vec<String>> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .from_path(path)
        .unwrap();
    reader
        .records()
        .map(|record| record.unwrap().iter().map(String::from).collect())
        .collect()
}

fn expected() -> Vec<Vec<String>> {
    let mut rows = vec![HEADER.map(String::from).to_vec()];
    for (name, amount, double, (y, m, d)) in ROWS {
        rows.push(vec![
            name.into(),
            amount.to_string(),
            double.to_string(),
            format!("{y}-{m:02}-{d:02}"),
        ]);
    }
    rows
}

#[tokio::test]
async fn every_conversion_keeps_numbers_dates_formula_values_and_unicode() {
    let dir = tempfile::tempdir().unwrap();
    for from in INPUTS {
        let folder = dir.path().join(from.id());
        fs::create_dir(&folder).unwrap();
        let input = write_input(&folder, from);
        for to in OUTPUTS.into_iter().filter(|to| *to != from) {
            let job = convert(&input, to, OptionValues::default()).await;
            let outputs = files(job);
            let cells = match to {
                Format::Csv => text_cells(&outputs[0], b','),
                Format::Tsv => text_cells(&outputs[0], b'\t'),
                _ => workbook_cells(&outputs[0]),
            };
            assert_eq!(cells, expected(), "{from:?} to {to:?}");
            assert_eq!(inspect(&outputs[0]).format, Some(to), "{from:?} to {to:?}");
        }
    }
}

#[tokio::test]
async fn workbooks_give_one_text_file_per_sheet_with_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), Format::Xlsx);
    let outputs = files(convert(&input, Format::Csv, OptionValues::default()).await);
    let names = ["book-Sales.csv", "book-Notes.csv"].map(|name| dir.path().join(name));
    assert_eq!(outputs, names);
    assert_eq!(fs::read_to_string(&outputs[1]).unwrap(), "Check → done\n");
    let ods = files(convert(&input, Format::Ods, OptionValues::default()).await);
    let book = open_workbook_auto(&ods[0]).unwrap();
    assert_eq!(book.sheet_names(), ["Sales", "Notes", "Empty"]);
}

#[tokio::test]
async fn csv_delimiter_and_encoding_are_detected_or_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("prices.csv");
    fs::write(&input, b"Name;Price\nCaf\xE9;3.5\n").unwrap();
    let outputs = files(convert(&input, Format::Xlsx, OptionValues::default()).await);
    let mut book = open_workbook_auto(&outputs[0]).unwrap();
    let range = book.worksheet_range_at(0).unwrap().unwrap();
    assert_eq!(range.get((1, 0)), Some(&Data::String("Café".into())));
    assert_eq!(range.get((1, 1)), Some(&Data::Float(3.5)));
    let mut options = OptionValues::default();
    options.insert("delimiter", OptionValue::Text("comma".into()));
    options.insert("encoding", OptionValue::Text("windows-1251".into()));
    let outputs = files(convert(&input, Format::Tsv, options).await);
    let cells = text_cells(&outputs[0], b'\t');
    assert_eq!(cells, [["Name;Price"], ["Cafй;3.5"]]);
}
