//! Spreadsheet plumbing shared by every bulk import (`.xlsx` / `.csv`).
//!
//! Rules (same for all imports): the first non-empty row is the header, headers are matched
//! case-insensitively after trimming, a UTF-8 BOM is stripped, fully blank rows are skipped,
//! row numbers are 1-based spreadsheet rows (header = row 1 in a normal file) and problems
//! with the whole file use row 0. Imports are all-or-nothing; a rejected file gets a 422
//! [`ImportReport`].

use std::io::Cursor;

use axum::{
    Json,
    extract::Multipart,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use calamine::{Data, Reader, Xlsx};
use serde::Serialize;
use utoipa::ToSchema;

use crate::error::{ApiError, FieldError};

pub const MAX_FILE_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_ROWS: usize = 1000;
pub const XLSX_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct RowError {
    /// Spreadsheet row (header = 1); 0 for problems with the whole file.
    pub row: u32,
    pub field: String,
    pub message: String,
}

impl RowError {
    pub fn new(row: u32, field: &str, message: impl Into<String>) -> Self {
        Self {
            row,
            field: field.into(),
            message: message.into(),
        }
    }

    pub fn from_field(row: u32, err: &FieldError) -> Self {
        Self::new(row, &err.field, err.message.clone())
    }
}

#[derive(Serialize, ToSchema)]
pub struct ImportResult {
    pub created: u32,
}

/// 422 body of a rejected import.
#[derive(Serialize, ToSchema)]
pub struct ImportReport {
    pub title: String,
    pub status: u16,
    pub errors: Vec<RowError>,
}

/// 422 `application/problem+json` response listing every row error (sorted by row).
pub fn report(mut errors: Vec<RowError>) -> Response {
    errors.sort_by_key(|e| e.row);
    let body = ImportReport {
        title: "Validation Failed".into(),
        status: 422,
        errors,
    };
    let mut res = (StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/problem+json"),
    );
    res
}

/// Reads the multipart field `file` (max [`MAX_FILE_BYTES`], else 413).
pub async fn read_upload(mut multipart: Multipart) -> Result<Option<(String, Vec<u8>)>, ApiError> {
    let mut file = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::BadRequest("invalid multipart body".into()))?
    {
        if field.name() != Some("file") {
            continue;
        }
        let filename = field.file_name().unwrap_or_default().to_owned();
        let mut bytes = Vec::new();
        while let Some(chunk) = field.chunk().await.map_err(|_| ApiError::PayloadTooLarge)? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MAX_FILE_BYTES {
                return Err(ApiError::PayloadTooLarge);
            }
        }
        file = Some((filename, bytes));
    }
    Ok(file)
}

/// An `.xlsx` attachment response (import templates).
pub fn xlsx_attachment(bytes: Vec<u8>, filename: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, XLSX_MIME.to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        bytes,
    )
        .into_response()
}

fn cells_from_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, RowError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(bytes);
    // Index rows by their physical line so reported row numbers match the file even though
    // the reader skips blank lines.
    let mut rows: Vec<Vec<String>> = Vec::new();
    for record in reader.records() {
        let record =
            record.map_err(|_| RowError::new(0, "file", "Berkas CSV tidak dapat dibaca (gunakan UTF-8)"))?;
        // 1-based physical line from the record's byte offset (csv's own line counter does
        // not count skipped blank lines).
        let line = record.position().map_or(rows.len() + 1, |p| {
            let mut offset = usize::try_from(p.byte()).unwrap_or(bytes.len()).min(bytes.len());
            // The reported start may include the blank lines the reader skipped.
            while offset < bytes.len() && matches!(bytes[offset], b'\r' | b'\n') {
                offset += 1;
            }
            bytes[..offset].iter().filter(|&&b| b == b'\n').count() + 1
        });
        if rows.len() < line - 1 {
            rows.resize(line - 1, Vec::new());
        }
        rows.push(record.iter().map(str::to_owned).collect());
    }
    Ok(rows)
}

fn cells_from_xlsx(bytes: &[u8]) -> Result<Vec<Vec<String>>, RowError> {
    let unreadable = || RowError::new(0, "file", "Berkas Excel tidak dapat dibaca");
    let mut workbook: Xlsx<_> =
        calamine::open_workbook_from_rs(Cursor::new(bytes)).map_err(|_| unreadable())?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or_else(unreadable)?
        .map_err(|_| unreadable())?;
    // Keep absolute row numbers: calamine ranges start at the first used cell.
    let (start_row, start_col) = range.start().unwrap_or((0, 0));
    let mut rows: Vec<Vec<String>> = vec![Vec::new(); start_row as usize];
    rows.extend(range.rows().map(|r| {
        std::iter::repeat_n(String::new(), start_col as usize)
            .chain(r.iter().map(|c| match c {
                Data::Empty => String::new(),
                Data::Float(f) if f.fract() == 0.0 => format!("{f:.0}"),
                other => other.to_string(),
            }))
            .collect()
    }));
    Ok(rows)
}

/// All cells of the first sheet (`.xlsx`) or the file (`.csv`), by physical row.
pub fn read_cells(bytes: &[u8], filename: &str) -> Result<Vec<Vec<String>>, RowError> {
    let lower = filename.to_lowercase();
    if lower.ends_with(".csv") {
        cells_from_csv(bytes)
    } else if lower.ends_with(".xlsx") {
        cells_from_xlsx(bytes)
    } else {
        Err(RowError::new(0, "file", "Format harus .xlsx atau .csv"))
    }
}

/// One expected column: accepted header names (lowercase) and whether it must be present.
pub struct Column {
    pub names: &'static [&'static str],
    pub required: bool,
}

/// One non-blank data row.
pub struct Row {
    /// 1-based spreadsheet row.
    pub row: u32,
    cells: Vec<String>,
    cols: std::rc::Rc<[Option<usize>]>,
}

impl Row {
    /// Raw cell of the `i`-th declared column ("" when the column or cell is absent).
    pub fn get(&self, i: usize) -> &str {
        self.cols
            .get(i)
            .copied()
            .flatten()
            .and_then(|c| self.cells.get(c))
            .map_or("", String::as_str)
    }
}

/// Finds the header, maps the declared columns and returns the non-blank data rows.
/// `Err` holds whole-file problems (unreadable, empty, missing headers, too many rows).
pub fn table(bytes: &[u8], filename: &str, columns: &[Column]) -> Result<Vec<Row>, Vec<RowError>> {
    let cells = read_cells(bytes, filename).map_err(|e| vec![e])?;
    let mut iter = cells.into_iter().enumerate();
    let (header_idx, header) = iter
        .by_ref()
        .find(|(_, row)| row.iter().any(|c| !c.trim().is_empty()))
        .ok_or_else(|| vec![RowError::new(0, "file", "Berkas kosong")])?;
    let header: Vec<String> = header.iter().map(|h| h.trim().to_lowercase()).collect();
    let cols: Vec<Option<usize>> = columns
        .iter()
        .map(|c| header.iter().position(|h| c.names.contains(&h.as_str())))
        .collect();
    if columns
        .iter()
        .zip(&cols)
        .any(|(c, idx)| c.required && idx.is_none())
    {
        let required: Vec<&str> = columns
            .iter()
            .filter(|c| c.required)
            .map(|c| c.names[0])
            .collect();
        return Err(vec![RowError::new(
            header_idx as u32 + 1,
            "header",
            format!("Kolom wajib: {}", required.join(", ")),
        )]);
    }
    let cols: std::rc::Rc<[Option<usize>]> = cols.into();
    let rows: Vec<Row> = iter
        .filter(|(_, cells)| cells.iter().any(|c| !c.trim().is_empty()))
        .map(|(idx, cells)| Row {
            row: idx as u32 + 1,
            cells,
            cols: cols.clone(),
        })
        .collect();
    if rows.len() > MAX_ROWS {
        return Err(vec![RowError::new(
            0,
            "file",
            format!("Maksimal {MAX_ROWS} baris per impor"),
        )]);
    }
    if rows.is_empty() {
        return Err(vec![RowError::new(0, "file", "Tidak ada baris data")]);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLS: &[Column] = &[
        Column {
            names: &["text", "teks"],
            required: true,
        },
        Column {
            names: &["note"],
            required: false,
        },
    ];

    #[test]
    fn finds_header_aliases_case_insensitively() {
        let rows = table("\u{feff}\n NOTE ,Teks\n\nx,hello\n,\n".as_bytes(), "a.csv", COLS).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].row, 4);
        assert_eq!(rows[0].get(0), "hello");
        assert_eq!(rows[0].get(1), "x");
    }

    #[test]
    fn optional_columns_may_be_absent() {
        let rows = table(b"text\nhello\n", "a.csv", COLS).unwrap();
        assert_eq!(rows[0].get(1), "");
    }

    #[test]
    fn reports_missing_columns_by_name() {
        let errs = table(b"note\nx\n", "a.csv", COLS).err().unwrap();
        assert_eq!(errs, [RowError::new(1, "header", "Kolom wajib: text")]);
    }

    #[test]
    fn rejects_unknown_extension_and_empty_file() {
        assert_eq!(table(b"text\n", "a.txt", COLS).err().unwrap()[0].field, "file");
        assert_eq!(
            table(b"text\n\n", "a.csv", COLS).err().unwrap(),
            [RowError::new(0, "file", "Tidak ada baris data")]
        );
    }
}
