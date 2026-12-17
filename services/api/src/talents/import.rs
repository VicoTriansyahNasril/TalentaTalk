//! Bulk talent import from `.xlsx` or `.csv` (columns `name`, `email`, `password`).
//!
//! All-or-nothing: every row is validated first (format, duplicates inside the file, emails
//! that already exist). Any error returns a 422 report with 1-based spreadsheet row numbers
//! (the header is row 1) and nothing is inserted.

use std::{collections::HashMap, io::Cursor};

use axum::{
    Json,
    extract::{Multipart, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use calamine::{Data, Reader, Xlsx};
use futures::{StreamExt, stream};
use rust_xlsxwriter::{Format, Workbook};
use serde::Serialize;
use serde_json::json;
use utoipa::ToSchema;

use crate::{
    auth::{extract::AuthUser, password},
    db::{self, AuditEntry},
    error::ApiError,
    state::AppState,
    users::{self, NewMember},
    validate,
};

pub const MAX_FILE_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_ROWS: usize = 1000;
const XLSX_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRow {
    pub row: u32,
    pub name: String,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct RowError {
    /// Spreadsheet row (header = 1); 0 for problems with the whole file.
    pub row: u32,
    pub field: String,
    pub message: String,
}

impl RowError {
    fn new(row: u32, field: &str, message: impl Into<String>) -> Self {
        Self {
            row,
            field: field.into(),
            message: message.into(),
        }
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

fn report(errors: Vec<RowError>) -> Response {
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
    let (start_row, _) = range.start().unwrap_or((0, 0));
    let mut rows: Vec<Vec<String>> = vec![Vec::new(); start_row as usize];
    rows.extend(range.rows().map(|r| {
        r.iter()
            .map(|c| match c {
                Data::Empty => String::new(),
                Data::Float(f) if f.fract() == 0.0 => format!("{f:.0}"),
                other => other.to_string(),
            })
            .collect()
    }));
    Ok(rows)
}

/// Valid rows plus per-row errors found without touching the database.
#[derive(Debug)]
pub struct Parsed {
    pub rows: Vec<ImportRow>,
    pub errors: Vec<RowError>,
}

/// Parses and validates rows. `Err` is reserved for problems with the whole file.
pub fn parse(bytes: &[u8], filename: &str) -> Result<Parsed, Vec<RowError>> {
    let lower = filename.to_lowercase();
    let cells = if lower.ends_with(".csv") {
        cells_from_csv(bytes)
    } else if lower.ends_with(".xlsx") {
        cells_from_xlsx(bytes)
    } else {
        Err(RowError::new(0, "file", "Format harus .xlsx atau .csv"))
    }
    .map_err(|e| vec![e])?;

    let mut iter = cells.into_iter().enumerate();
    // The first non-empty row is the header.
    let (header_idx, header) = iter
        .by_ref()
        .find(|(_, row)| row.iter().any(|c| !c.trim().is_empty()))
        .ok_or_else(|| vec![RowError::new(0, "file", "Berkas kosong")])?;
    let header_row = header_idx as u32 + 1;
    let col = |names: &[&str]| {
        header
            .iter()
            .position(|h| names.contains(&h.trim().to_lowercase().as_str()))
    };
    let (Some(name_col), Some(email_col), Some(pw_col)) = (
        col(&["name", "nama"]),
        col(&["email", "e-mail"]),
        col(&["password", "kata sandi", "kata_sandi"]),
    ) else {
        return Err(vec![RowError::new(
            header_row,
            "header",
            "Kolom wajib: name, email, password",
        )]);
    };

    let mut rows = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashMap<String, u32> = HashMap::new();
    for (idx, cells) in iter {
        if cells.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let row = idx as u32 + 1;
        let get = |i: usize| cells.get(i).map(String::as_str).unwrap_or("");
        let name = validate::name("name", get(name_col));
        let email = validate::email("email", get(email_col));
        let pw = get(pw_col).to_owned();
        let pw_ok = validate::password("password", &pw);
        for err in [name.as_ref().err(), email.as_ref().err(), pw_ok.as_ref().err()]
            .into_iter()
            .flatten()
        {
            errors.push(RowError::new(row, &err.field, err.message.clone()));
        }
        if let Ok(email) = &email {
            if let Some(first) = seen.get(email) {
                errors.push(RowError::new(
                    row,
                    "email",
                    format!("Email duplikat dengan baris {first}"),
                ));
            } else {
                seen.insert(email.clone(), row);
            }
        }
        if let (Ok(name), Ok(email), Ok(())) = (name, email, pw_ok) {
            rows.push(ImportRow {
                row,
                name,
                email,
                password: pw,
            });
        }
    }
    if rows.len() + errors.len() > MAX_ROWS {
        return Err(vec![RowError::new(
            0,
            "file",
            format!("Maksimal {MAX_ROWS} baris per impor"),
        )]);
    }
    if rows.is_empty() && errors.is_empty() {
        return Err(vec![RowError::new(0, "file", "Tidak ada baris data")]);
    }
    Ok(Parsed { rows, errors })
}

/// Import talents from an `.xlsx` or `.csv` file (multipart field `file`, max 5 MB, 1000 rows).
#[utoipa::path(
    operation_id = "import_talents",
    post, path = "/v1/talents/import", tag = "talents", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", description = "Field `file`: .xlsx atau .csv"),
    responses(
        (status = 200, body = ImportResult),
        (status = 413, body = crate::error::Problem),
        (status = 422, body = ImportReport),
    )
)]
pub async fn import(
    State(state): State<AppState>,
    auth: AuthUser,
    mut multipart: Multipart,
) -> Result<Response, ApiError> {
    let org = auth.require_org_admin()?;
    let mut file: Option<(String, Vec<u8>)> = None;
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
    let Some((filename, bytes)) = file else {
        return Ok(report(vec![RowError::new(0, "file", "Berkas wajib diunggah")]));
    };

    let Parsed { rows, mut errors } = match parse(&bytes, &filename) {
        Ok(parsed) => parsed,
        Err(errors) => return Ok(report(errors)),
    };

    // Report everything in one pass: format errors and emails that already exist.
    let emails: Vec<String> = rows.iter().map(|r| r.email.clone()).collect();
    let existing: Vec<String> = sqlx::query_scalar("SELECT email FROM existing_emails($1)")
        .bind(&emails)
        .fetch_all(&state.db)
        .await?;
    errors.extend(
        rows.iter()
            .filter(|r| existing.contains(&r.email))
            .map(|r| RowError::new(r.row, "email", "Email sudah terdaftar")),
    );
    if !errors.is_empty() {
        errors.sort_by_key(|e| e.row);
        return Ok(report(errors));
    }

    // Argon2 is deliberately slow: hash in parallel, bounded by the CPU count.
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get());
    let passwords: Vec<String> = rows.iter().map(|r| r.password.clone()).collect();
    let hashes: Vec<String> = stream::iter(passwords.into_iter().map(password::hash))
        .buffered(workers)
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;

    let mut tx = db::scoped(&state.db, &auth).await?;
    for (row, hash) in rows.iter().zip(&hashes) {
        users::create_member(
            &mut tx,
            NewMember {
                organization_id: org,
                role: "talent",
                name: &row.name,
                email: &row.email,
                password_hash: hash,
            },
        )
        .await?;
    }
    db::audit(
        &mut tx,
        AuditEntry {
            org: Some(org),
            actor: Some(auth.user_id),
            action: "talent.imported",
            target_type: "organization",
            target_id: Some(org),
            metadata: json!({ "count": rows.len(), "filename": filename }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ImportResult {
        created: rows.len() as u32,
    })
    .into_response())
}

/// Download the import template (.xlsx).
#[utoipa::path(
    operation_id = "download_talent_import_template",
    get, path = "/v1/talents/import/template", tag = "talents", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>))
)]
pub async fn template(auth: AuthUser) -> Result<Response, ApiError> {
    auth.require_org_admin()?;
    let bytes = build_template().map_err(|e| ApiError::Internal(anyhow::anyhow!("template: {e}")))?;
    Ok((
        [
            (header::CONTENT_TYPE, XLSX_MIME),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"template-impor-talenta.xlsx\"",
            ),
        ],
        bytes,
    )
        .into_response())
}

fn build_template() -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet().set_name("Talenta")?;
    let bold = Format::new().set_bold();
    ws.write_row_with_format(0, 0, ["name", "email", "password"], &bold)?;
    ws.write_row(1, 0, ["Budi Santoso", "budi@contoh.com", "ganti-sandi-ini"])?;
    ws.set_column_width(0, 28)?;
    ws.set_column_width(1, 32)?;
    ws.set_column_width(2, 20)?;
    wb.save_to_buffer()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_csv_with_bom_and_blank_rows() {
        let csv = "\u{feff} Name ,EMAIL,Password\n\nBudi, Budi@X.test ,rahasia-123\n , , \n";
        let parsed = parse(csv.as_bytes(), "a.csv").unwrap();
        assert!(parsed.errors.is_empty());
        assert_eq!(
            parsed.rows,
            [ImportRow {
                row: 3,
                name: "Budi".into(),
                email: "budi@x.test".into(),
                password: "rahasia-123".into()
            }]
        );
    }

    #[test]
    fn rejects_missing_headers() {
        let errs = parse(b"nama,email\nBudi,b@x.test\n", "a.csv").unwrap_err();
        assert_eq!(
            errs,
            [RowError::new(1, "header", "Kolom wajib: name, email, password")]
        );
    }

    #[test]
    fn reports_invalid_email_and_short_password_by_row() {
        let errs = parse(b"name,email,password\nBudi,bukan-email,123\n", "a.csv")
            .unwrap()
            .errors;
        let got: Vec<(u32, &str)> = errs.iter().map(|e| (e.row, e.field.as_str())).collect();
        assert_eq!(got, [(2, "email"), (2, "password")]);
    }

    #[test]
    fn reports_duplicate_email_within_file() {
        let csv = b"name,email,password\nA,a@x.test,rahasia-123\nB,A@X.test,rahasia-123\n";
        let parsed = parse(csv, "a.csv").unwrap();
        assert_eq!(
            parsed.errors,
            [RowError::new(3, "email", "Email duplikat dengan baris 2")]
        );
    }

    #[test]
    fn template_round_trips_through_parser() {
        let bytes = build_template().unwrap();
        let rows = parse(&bytes, "template.xlsx").unwrap().rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].email, "budi@contoh.com");
    }
}
