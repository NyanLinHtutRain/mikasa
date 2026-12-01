//! Workbooks written in the test with formulas whose last values are cached, like saved files.
use chrono::{NaiveDate, NaiveDateTime};
use rust_xlsxwriter::{ExcelDateTime, Formula, Workbook};
use spreadsheet_ods::{Value, WorkBook};
use std::fs;
use std::io::Write;
use std::path::Path;

/// Name, amount, a formula doubling the amount, and a date as year, month and day.
pub type Row = (&'static str, f64, f64, (u16, u8, u8));

pub const ROWS: [Row; 2] = [
    ("Zoë 日本", 3.0, 6.0, (2024, 3, 15)),
    ("Ünïcödé ✓", 2.5, 5.0, (2024, 3, 16)),
];
pub const HEADER: [&str; 4] = ["Name", "Amount", "Double", "Day"];

fn date((year, month, day): (u16, u8, u8)) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(year.into(), month.into(), day.into())
        .unwrap()
        .into()
}

/// Sheets `Sales` with the rows, `Notes` with one note and an empty `Empty`.
pub fn xlsx(path: &Path) {
    let mut book = Workbook::new();
    let day = rust_xlsxwriter::Format::new().set_num_format("yyyy-mm-dd");
    let sales = book.add_worksheet().set_name("Sales").unwrap();
    for (column, title) in (0u16..).zip(HEADER) {
        sales.write_string(0, column, title).unwrap();
    }
    for (row, (name, amount, double, (y, m, d))) in (1u32..).zip(ROWS) {
        sales.write_string(row, 0, name).unwrap();
        sales.write_number(row, 1, amount).unwrap();
        let formula = Formula::new(format!("=B{}*2", row + 1)).set_result(double.to_string());
        sales.write_formula(row, 2, formula).unwrap();
        let value = ExcelDateTime::from_ymd(y, m, d).unwrap();
        sales
            .write_datetime_with_format(row, 3, &value, &day)
            .unwrap();
    }
    let notes = book.add_worksheet().set_name("Notes").unwrap();
    notes.write_string(0, 0, "Check → done").unwrap();
    book.add_worksheet().set_name("Empty").unwrap();
    book.save(path).unwrap();
}

pub fn ods(path: &Path) {
    let mut book = WorkBook::new_empty();
    let mut sheet = spreadsheet_ods::Sheet::new("Sales");
    for (column, title) in (0u32..).zip(HEADER) {
        sheet.set_value(0, column, title);
    }
    for (row, (name, amount, double, day)) in (1u32..).zip(ROWS) {
        sheet.set_value(row, 0, name);
        sheet.set_value(row, 1, amount);
        sheet.set_value(row, 2, double);
        sheet.set_formula(row, 2, format!("of:=[.B{}]*2", row + 1));
        sheet.set_value(row, 3, Value::DateTime(date(day)));
    }
    book.push_sheet(sheet);
    spreadsheet_ods::write_ods(&mut book, path).unwrap();
}

pub fn csv(path: &Path, delimiter: char) {
    let mut text = HEADER.join(&delimiter.to_string());
    for (name, amount, double, (y, m, d)) in ROWS {
        let fields = [
            name.to_string(),
            amount.to_string(),
            double.to_string(),
            format!("{y}-{m:02}-{d:02}"),
        ];
        text.push('\n');
        text.push_str(&fields.join(&delimiter.to_string()));
    }
    text.push('\n');
    fs::write(path, text).unwrap();
}

/// A BIFF8 workbook with one sheet `Sales`; dates use the built-in date format 14.
pub fn xls(path: &Path) {
    let mut sheet = record(0x0809, &bof(0x0010));
    for (column, title) in (0u16..).zip(HEADER) {
        sheet.extend(record(0x0204, &label(0, column, title)));
    }
    for (row, (name, amount, double, (y, m, d))) in (1u16..).zip(ROWS) {
        sheet.extend(record(0x0204, &label(row, 0, name)));
        sheet.extend(record(0x0203, &cell(row, 1, 0, amount)));
        let mut formula = cell(row, 2, 0, double);
        formula.extend([0, 0, 0, 0, 0, 0, 0, 0]);
        sheet.extend(record(0x0006, &formula));
        let serial = ExcelDateTime::from_ymd(y, m, d).unwrap().to_excel();
        sheet.extend(record(0x0203, &cell(row, 3, 1, serial)));
    }
    sheet.extend(record(0x000A, &[]));
    let mut globals = record(0x0809, &bof(0x0005));
    for format in [0u16, 14] {
        let mut xf = vec![0, 0];
        xf.extend(format.to_le_bytes());
        xf.resize(20, 0);
        globals.extend(record(0x00E0, &xf));
    }
    let name = "Sales";
    let bound_sheet_len = 4 + 8 + name.len();
    let sheet_offset = (globals.len() + bound_sheet_len + 4) as u32;
    let mut bound = sheet_offset.to_le_bytes().to_vec();
    bound.extend([0, 0, name.len() as u8, 0]);
    bound.extend(name.as_bytes());
    globals.extend(record(0x0085, &bound));
    globals.extend(record(0x000A, &[]));
    globals.extend(sheet);
    let mut file = cfb::create(path).unwrap();
    let mut stream = file.create_stream("Workbook").unwrap();
    stream.write_all(&globals).unwrap();
    drop(stream);
    file.flush().unwrap();
}

fn record(kind: u16, data: &[u8]) -> Vec<u8> {
    let mut bytes = kind.to_le_bytes().to_vec();
    bytes.extend((data.len() as u16).to_le_bytes());
    bytes.extend(data);
    bytes
}

fn bof(kind: u16) -> Vec<u8> {
    let mut data = 0x0600u16.to_le_bytes().to_vec();
    data.extend(kind.to_le_bytes());
    data.resize(16, 0);
    data
}

fn position(row: u16, column: u16, xf: u16) -> Vec<u8> {
    [row, column, xf]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

fn cell(row: u16, column: u16, xf: u16, value: f64) -> Vec<u8> {
    let mut data = position(row, column, xf);
    data.extend(value.to_le_bytes());
    data
}

/// A LABEL with the text stored as UTF-16.
fn label(row: u16, column: u16, text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut data = position(row, column, 0);
    data.extend((units.len() as u16).to_le_bytes());
    data.push(1);
    data.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    data
}
