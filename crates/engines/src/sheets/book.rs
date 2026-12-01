//! XLSX, XLS and ODS workbooks read with calamine; formulas keep their last calculated values.
use super::{Cell, Sheet, date, failed};
use calamine::{Data, ExcelDateTime, Range, Reader, SheetType, Sheets, open_workbook};
use chrono::NaiveTime;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use std::path::Path;

pub(super) fn read(input: &Path, from: Format) -> Result<Vec<Sheet>, OpError> {
    let book = match from {
        Format::Xlsx => open_workbook(input)
            .map(Sheets::Xlsx)
            .map_err(calamine::Error::Xlsx),
        Format::Xls => open_workbook(input)
            .map(Sheets::Xls)
            .map_err(calamine::Error::Xls),
        Format::Ods => open_workbook(input)
            .map(Sheets::Ods)
            .map_err(calamine::Error::Ods),
        _ => return Err(OpError::Unsupported),
    };
    let mut book = book.map_err(unreadable)?;
    let names: Vec<String> = book
        .sheets_metadata()
        .iter()
        .filter(|sheet| sheet.typ == SheetType::WorkSheet)
        .map(|sheet| sheet.name.clone())
        .collect();
    let mut sheets = Vec::with_capacity(names.len());
    for name in names {
        let range = book.worksheet_range(&name).map_err(unreadable)?;
        sheets.push(Sheet {
            rows: rows(&range),
            name,
        });
    }
    if sheets.is_empty() {
        return Err(OpError::InvalidOptions(
            "This workbook has no sheets with cells, only charts or macros.".into(),
        ));
    }
    Ok(sheets)
}

fn unreadable(error: calamine::Error) -> OpError {
    match error {
        calamine::Error::Xls(calamine::XlsError::Password)
        | calamine::Error::Ods(calamine::OdsError::Password) => OpError::InvalidOptions(
            "This workbook is protected by a password, which Mikasa cannot open. Remove the password in your spreadsheet app and try again.".into(),
        ),
        other => failed(other),
    }
}

/// Rows from cell A1, so cells keep their place when the used range starts lower or further right.
fn rows(range: &Range<Data>) -> Vec<Vec<Cell>> {
    let Some((top, left)) = range.start() else {
        return Vec::new();
    };
    let width = left as usize + range.width();
    let mut rows = vec![vec![Cell::Empty; width]; top as usize];
    for row in range.rows() {
        let mut cells = vec![Cell::Empty; left as usize];
        cells.extend(row.iter().map(cell));
        rows.push(cells);
    }
    rows
}

fn cell(data: &Data) -> Cell {
    match data {
        Data::Empty => Cell::Empty,
        Data::Int(value) => Cell::Number(*value as f64),
        Data::Float(value) => Cell::Number(*value),
        Data::String(text) => Cell::Text(text.clone()),
        Data::Bool(value) => Cell::Bool(*value),
        Data::Error(error) => Cell::Text(error.to_string()),
        Data::DateTime(value) => excel_date(value),
        Data::DateTimeIso(text) => date(text).unwrap_or_else(|| Cell::Text(text.clone())),
        Data::DurationIso(text) => time_of_day(text).unwrap_or_else(|| Cell::Text(text.clone())),
    }
}

/// Durations stay numbers of days; serials below one day are times of day.
fn excel_date(value: &ExcelDateTime) -> Cell {
    match value.as_datetime() {
        Some(date) if value.is_datetime() && value.as_f64() < 1.0 => Cell::Time(date.time()),
        Some(date) if value.is_datetime() => Cell::Date(date),
        _ => Cell::Number(value.as_f64()),
    }
}

/// ODS time cells such as `PT09H30M05S`, when shorter than a day.
fn time_of_day(text: &str) -> Option<Cell> {
    let rest = text.strip_prefix("PT")?;
    let (hours, rest) = rest.split_once('H')?;
    let (minutes, seconds) = rest.split_once('M')?;
    let seconds: f64 = seconds.strip_suffix('S')?.parse().ok()?;
    let whole = hours.parse::<u32>().ok()? * 3600 + minutes.parse::<u32>().ok()? * 60;
    let nanos = (seconds.fract() * 1e9).round() as u32;
    NaiveTime::from_num_seconds_from_midnight_opt(whole + seconds.trunc() as u32, nanos)
        .map(Cell::Time)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::ExcelDateTimeType;

    #[test]
    fn excel_serials_become_dates_times_or_numbers() {
        let serial = |value, kind| ExcelDateTime::new(value, kind, false);
        let noon = NaiveTime::from_hms_opt(12, 0, 0).unwrap();
        let Cell::Date(date) = excel_date(&serial(45366.5, ExcelDateTimeType::DateTime)) else {
            panic!("not a date");
        };
        assert_eq!(date.to_string(), "2024-03-15 12:00:00");
        assert_eq!(
            excel_date(&serial(0.5, ExcelDateTimeType::DateTime)),
            Cell::Time(noon)
        );
        assert_eq!(
            excel_date(&serial(1.5, ExcelDateTimeType::TimeDelta)),
            Cell::Number(1.5)
        );
    }

    #[test]
    fn ods_times_shorter_than_a_day_are_times() {
        let time = NaiveTime::from_hms_opt(9, 30, 5).unwrap();
        assert_eq!(time_of_day("PT09H30M05S"), Some(Cell::Time(time)));
        assert_eq!(time_of_day("PT25H00M00S"), None);
        assert_eq!(time_of_day("P1DT2H"), None);
    }
}
