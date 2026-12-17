//! Bulk talent import from `.xlsx` or `.csv` (columns `name`, `email`, `password`).
//!
//! All-or-nothing: every row is validated first (format, duplicates inside the file, emails
//! that already exist). Any error returns a 422 report with 1-based spreadsheet row numbers
//! (the header is row 1) and nothing is inserted.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Multipart, State},
    response::{IntoResponse, Response},
};
use futures::{StreamExt, stream};
use rust_xlsxwriter::{Format, Workbook};
use serde_json::json;

use super::email_conflict;
pub use crate::sheet::{ImportReport, ImportResult, MAX_FILE_BYTES, RowError};
use crate::{
    auth::{extract::AuthUser, password},
    db::{self, AuditEntry},
    error::ApiError,
    sheet::{self, Column, report},
    state::AppState,
    users::{self, NewMember},
    validate,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRow {
    pub row: u32,
    pub name: String,
    pub email: String,
    pub password: String,
}

const COLUMNS: &[Column] = &[
    Column {
        names: &["name", "nama"],
        required: true,
    },
    Column {
        names: &["email", "e-mail"],
        required: true,
    },
    Column {
        names: &["password", "kata sandi", "kata_sandi"],
        required: true,
    },
];

/// Valid rows plus per-row errors found without touching the database.
#[derive(Debug)]
pub struct Parsed {
    pub rows: Vec<ImportRow>,
    pub errors: Vec<RowError>,
}

/// Parses and validates rows. `Err` is reserved for problems with the whole file.
pub fn parse(bytes: &[u8], filename: &str) -> Result<Parsed, Vec<RowError>> {
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashMap<String, u32> = HashMap::new();
    for r in sheet::table(bytes, filename, COLUMNS)? {
        let row = r.row;
        let name = validate::name("name", r.get(0));
        let email = validate::email("email", r.get(1));
        let pw = r.get(2).to_owned();
        let pw_ok = validate::password("password", &pw);
        for err in [name.as_ref().err(), email.as_ref().err(), pw_ok.as_ref().err()]
            .into_iter()
            .flatten()
        {
            errors.push(RowError::from_field(row, err));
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
    Ok(Parsed { rows, errors })
}

/// Import talents from an `.xlsx` or `.csv` file (multipart field `file`, max 5 MB, 1000 rows).
#[utoipa::path(
    operation_id = "import_talents",
    post, path = "/v1/talents/import", tag = "talents", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", description = "Field `file`: .xlsx atau .csv"),
    responses(
        (status = 200, body = ImportResult),
        (status = 409, body = crate::error::Problem),
        (status = 413, body = crate::error::Problem),
        (status = 429, body = crate::error::Problem),
        (status = 422, body = ImportReport),
    )
)]
pub async fn import(
    State(state): State<AppState>,
    auth: AuthUser,
    multipart: Multipart,
) -> Result<Response, ApiError> {
    let org = auth.require_org_admin()?;
    let file = sheet::read_upload(multipart).await?;
    let Some((filename, bytes)) = file else {
        return Ok(report(vec![RowError::new(0, "file", "Berkas wajib diunggah")]));
    };

    let Parsed { rows, mut errors } = match parse(&bytes, &filename) {
        Ok(parsed) => parsed,
        Err(errors) => return Ok(report(errors)),
    };

    // Report everything in one pass: format errors and addresses already in this organization.
    // Addresses of other organizations are only found by the insert below (no lookup across
    // organizations, so the report cannot be used to probe them).
    email_conflict::check(&state, &auth).await?;
    let emails: Vec<String> = rows.iter().map(|r| r.email.clone()).collect();
    let existing = {
        let mut tx = db::scoped(&state.db, &auth).await?;
        let found = email_conflict::own_org_emails(&mut tx, org, &emails, None).await?;
        tx.commit().await?;
        found
    };
    errors.extend(
        rows.iter()
            .filter(|r| existing.contains(&r.email))
            .map(|r| RowError::new(r.row, "email", email_conflict::OWN_ORG)),
    );
    if !errors.is_empty() {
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
        let created = users::create_member(
            &mut tx,
            NewMember {
                organization_id: org,
                role: "talent",
                name: &row.name,
                email: &row.email,
                password_hash: hash,
            },
        )
        .await;
        if let Err(ApiError::Conflict(_)) = created {
            return Err(email_conflict::unusable(&state, &auth, email_conflict::IMPORT_UNUSABLE).await);
        }
        created?;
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
    Ok(sheet::xlsx_attachment(bytes, "template-impor-talenta.xlsx"))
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
