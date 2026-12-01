//! XLSX with rust_xlsxwriter and ODS with spreadsheet-ods; values only, dates shown as ISO 8601.
use super::{Cell, Sheet, failed};
use chrono::{Datelike, NaiveTime, Timelike};
use mikasa_core::errors::OpError;
use rust_xlsxwriter::{ExcelDateTime, Workbook};
use spreadsheet_ods::format::FormatNumberStyle;
use spreadsheet_ods::{
    CellStyle, CellStyleRef, ValueFormatBoolean, ValueFormatDateTime, ValueFormatTimeDuration,
    ValueType, WorkBook,
};
use std::path::Path;

const DATE: &str = "yyyy-mm-dd";
const DATE_TIME: &str = "yyyy-mm-dd hh:mm:ss";
const TIME: &str = "hh:mm:ss";
/// Excel's sheet name limit.
const MAX_NAME: usize = 31;

pub(super) fn xlsx(sheets: &[Sheet], output: &Path) -> Result<(), OpError> {
    let date = rust_xlsxwriter::Format::new().set_num_format(DATE);
    let date_time = rust_xlsxwriter::Format::new().set_num_format(DATE_TIME);
    let time = rust_xlsxwriter::Format::new().set_num_format(TIME);
    let mut book = Workbook::new();
    let mut names: Vec<String> = Vec::with_capacity(sheets.len());
    for sheet in sheets {
        let name = excel_name(&sheet.name, &names);
        let worksheet = book.add_worksheet();
        worksheet.set_name(&name).map_err(failed)?;
        names.push(name);
        for (row, cells) in (0u32..).zip(&sheet.rows) {
            for (column, cell) in (0u16..).zip(cells) {
                let written = match cell {
                    Cell::Empty => continue,
                    Cell::Number(value) => worksheet.write_number(row, column, *value),
                    Cell::Bool(value) => worksheet.write_boolean(row, column, *value),
                    Cell::Text(text) => worksheet.write_string(row, column, text),
                    Cell::Date(_) | Cell::Time(_) => {
                        let format = match cell {
                            Cell::Time(_) => &time,
                            Cell::Date(value) if value.time() == NaiveTime::MIN => &date,
                            _ => &date_time,
                        };
                        match excel_date(cell) {
                            Some(value) => {
                                worksheet.write_datetime_with_format(row, column, &value, format)
                            }
                            None => worksheet.write_string(row, column, cell.text()),
                        }
                    }
                };
                written.map_err(failed)?;
            }
        }
    }
    book.save(output).map_err(failed)
}

/// The Excel date of a date or time cell; dates before 1900 or after 9999 have none and stay text.
fn excel_date(cell: &Cell) -> Option<ExcelDateTime> {
    let (date, time) = match cell {
        Cell::Date(value) => {
            let year = u16::try_from(value.year()).ok()?;
            let day = ExcelDateTime::from_ymd(year, value.month() as u8, value.day() as u8);
            (day.ok()?, value.time())
        }
        Cell::Time(value) => (ExcelDateTime::default(), *value),
        _ => return None,
    };
    let seconds = f64::from(time.second()) + f64::from(time.nanosecond()) / 1e9;
    date.and_hms(time.hour() as u16, time.minute() as u8, seconds)
        .ok()
}

/// `name` within Excel's rules: no `[]:*?/\`, at most 31 characters, unique ignoring case.
fn excel_name(name: &str, taken: &[String]) -> String {
    let clean: String = name
        .chars()
        .map(|c| if "[]:*?/\\".contains(c) { '_' } else { c })
        .collect();
    let clean = clean.trim_matches('\'');
    let base = if clean.is_empty() { "Sheet" } else { clean };
    let is_taken = |candidate: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(candidate));
    let mut candidate: String = base.chars().take(MAX_NAME).collect();
    let mut number = 1;
    while is_taken(&candidate) {
        number += 1;
        let suffix = format!(" ({number})");
        let room = MAX_NAME - suffix.chars().count();
        candidate = base.chars().take(room).collect::<String>() + &suffix;
    }
    candidate
}

/// Appends `hh:mm:ss`; date and duration formats have the same part builders but no shared trait.
macro_rules! clock {
    ($format:ident) => {
        $format.part_hours().style(FormatNumberStyle::Long).build();
        $format.part_text(":").build();
        $format
            .part_minutes()
            .style(FormatNumberStyle::Long)
            .build();
        $format.part_text(":").build();
        $format
            .part_seconds()
            .style(FormatNumberStyle::Long)
            .build();
    };
}

pub(super) fn ods(sheets: &[Sheet], output: &Path) -> Result<(), OpError> {
    let mut book = WorkBook::new_empty();
    let styles = OdsStyles::add(&mut book);
    for sheet in sheets {
        let mut table = spreadsheet_ods::Sheet::new(sheet.name.as_str());
        for (row, cells) in (0u32..).zip(&sheet.rows) {
            for (column, cell) in (0u32..).zip(cells) {
                match cell {
                    Cell::Empty => {}
                    Cell::Number(value) => table.set_value(row, column, *value),
                    Cell::Text(text) => table.set_value(row, column, text.as_str()),
                    Cell::Bool(value) => table.set_value(row, column, *value),
                    Cell::Date(value) if value.time() == NaiveTime::MIN => {
                        table.set_value(row, column, *value)
                    }
                    Cell::Date(value) => {
                        table.set_styled_value(row, column, *value, &styles.date_time)
                    }
                    Cell::Time(value) => table.set_value(row, column, *value - NaiveTime::MIN),
                }
            }
        }
        book.push_sheet(table);
    }
    spreadsheet_ods::write_ods(&mut book, output).map_err(failed)
}

struct OdsStyles {
    date_time: CellStyleRef,
}

impl OdsStyles {
    /// Formats for booleans, dates and times; numbers keep the application's general format.
    fn add(book: &mut WorkBook) -> Self {
        let mut boolean = ValueFormatBoolean::new_named("mikasa-bool");
        boolean.part_boolean().build();
        let boolean = book.add_boolean_format(boolean);
        let date = book.add_datetime_format(ods_date("mikasa-date", false));
        let date_time = book.add_datetime_format(ods_date("mikasa-datetime", true));
        let mut time = ValueFormatTimeDuration::new_named("mikasa-time");
        clock!(time);
        let time = book.add_timeduration_format(time);
        let style = |book: &mut WorkBook, name: &str, format| {
            book.add_cellstyle(CellStyle::new(name, format))
        };
        let boolean = style(book, "mikasa-bool", &boolean);
        let date = style(book, "mikasa-date", &date);
        let date_time = style(book, "mikasa-datetime", &date_time);
        let time = style(book, "mikasa-time", &time);
        book.add_def_style(ValueType::Boolean, boolean);
        book.add_def_style(ValueType::DateTime, date);
        book.add_def_style(ValueType::TimeDuration, time);
        Self { date_time }
    }
}

fn ods_date(name: &str, with_time: bool) -> ValueFormatDateTime {
    let mut format = ValueFormatDateTime::new_named(name);
    format.part_year().style(FormatNumberStyle::Long).build();
    format.part_text("-").build();
    format.part_month().style(FormatNumberStyle::Long).build();
    format.part_text("-").build();
    format.part_day().style(FormatNumberStyle::Long).build();
    if with_time {
        format.part_text(" ").build();
        clock!(format);
    }
    format
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_names_follow_excel_rules() {
        let taken = vec!["Sales".to_string()];
        assert_eq!(excel_name("Q1/Q2 [draft]", &taken), "Q1_Q2 _draft_");
        assert_eq!(excel_name("sales", &taken), "sales (2)");
        assert_eq!(excel_name("''", &taken), "Sheet");
        let long = "A very long sheet name that Excel refuses";
        assert_eq!(excel_name(long, &taken).chars().count(), MAX_NAME);
        let taken = vec![excel_name(long, &[])];
        assert!(excel_name(long, &taken).ends_with(" (2)"));
    }
}
