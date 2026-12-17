//! Bulk material imports (`.xlsx` / `.csv`) and their templates.
//!
//! Same rules as the talent import (see [`crate::sheet`]): every row is validated first, any
//! error returns one 422 report and nothing is inserted. Pronunciation items are checked for
//! duplicates inside the file and against the owner's existing items (same kind, same text
//! ignoring case). Exam items and interview questions are appended in file order after the
//! current last position.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Multipart, Path, State},
    response::{IntoResponse, Response},
};
use rust_xlsxwriter::{Format, Workbook};
use serde_json::json;
use uuid::Uuid;

use super::{
    Difficulty, PronunciationKind, begin,
    exams::{self, ItemDraft},
    interview::{self, QuestionDraft},
    pronunciation::{self, Draft, RawDraft},
};
use crate::{
    auth::{extract::AuthUser, jwt::Role},
    error::ApiError,
    sheet::{self, Column, ImportReport, ImportResult, RowError, report},
    state::AppState,
    validate::Errors,
};

/// Valid rows (with their spreadsheet row) plus per-row errors found without the database.
#[derive(Debug)]
pub struct Parsed<T> {
    pub rows: Vec<(u32, T)>,
    pub errors: Vec<RowError>,
}

const PRONUNCIATION_COLUMNS: &[Column] = &[
    Column {
        names: &["kind", "jenis"],
        required: true,
    },
    Column {
        names: &["category", "kategori"],
        required: true,
    },
    Column {
        names: &["text", "teks"],
        required: true,
    },
    Column {
        names: &["ipa"],
        required: true,
    },
    Column {
        names: &["meaning", "arti"],
        required: false,
    },
    Column {
        names: &["definition", "definisi"],
        required: false,
    },
    Column {
        names: &["difficulty", "kesulitan"],
        required: false,
    },
];

const EXAM_ITEM_COLUMNS: &[Column] = &[
    Column {
        names: &["sentence", "kalimat"],
        required: true,
    },
    Column {
        names: &["ipa"],
        required: true,
    },
];

const QUESTION_COLUMNS: &[Column] = &[
    Column {
        names: &["question", "pertanyaan"],
        required: true,
    },
    Column {
        names: &["position_tag", "posisi"],
        required: false,
    },
    Column {
        names: &["active", "aktif"],
        required: false,
    },
];

fn push_errors(errors: &mut Vec<RowError>, row: u32, field_errors: Errors) {
    errors.extend(field_errors.0.iter().map(|e| RowError::from_field(row, e)));
}

/// Parses pronunciation rows. Blank `difficulty` means `medium`.
pub fn parse_pronunciation(bytes: &[u8], filename: &str) -> Result<Parsed<Draft>, Vec<RowError>> {
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashMap<(PronunciationKind, String), u32> = HashMap::new();
    for r in sheet::table(bytes, filename, PRONUNCIATION_COLUMNS)? {
        let row = r.row;
        let kind = PronunciationKind::parse(r.get(0));
        if kind.is_none() {
            errors.push(RowError::new(
                row,
                "kind",
                format!("Jenis harus salah satu: {}", PronunciationKind::VALUES.join(", ")),
            ));
        }
        let difficulty = match r.get(6).trim() {
            "" => Some(Difficulty::Medium),
            raw => Difficulty::parse(raw),
        };
        if difficulty.is_none() {
            errors.push(RowError::new(
                row,
                "difficulty",
                format!("Kesulitan harus salah satu: {}", Difficulty::VALUES.join(", ")),
            ));
        }
        let mut field_errors = Errors::default();
        // Validate the text fields even when kind/difficulty are invalid, to report everything.
        let draft = RawDraft {
            kind: kind.unwrap_or(PronunciationKind::Word),
            category: r.get(1),
            text: r.get(2),
            ipa: r.get(3),
            meaning: Some(r.get(4)),
            definition: Some(r.get(5)),
            difficulty: difficulty.unwrap_or(Difficulty::Medium),
        }
        .validate(&mut field_errors);
        push_errors(&mut errors, row, field_errors);
        let (Some(kind), Some(_), Some(draft)) = (kind, difficulty, draft) else {
            continue;
        };
        let key = (kind, draft.text.to_lowercase());
        if let Some(first) = seen.get(&key) {
            errors.push(RowError::new(
                row,
                "text",
                format!("Teks duplikat dengan baris {first}"),
            ));
            continue;
        }
        seen.insert(key, row);
        rows.push((row, draft));
    }
    Ok(Parsed { rows, errors })
}

pub fn parse_exam_items(bytes: &[u8], filename: &str) -> Result<Parsed<ItemDraft>, Vec<RowError>> {
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for r in sheet::table(bytes, filename, EXAM_ITEM_COLUMNS)? {
        let mut field_errors = Errors::default();
        let draft = ItemDraft::validate(r.get(0), r.get(1), &mut field_errors);
        push_errors(&mut errors, r.row, field_errors);
        if let Some(d) = draft {
            rows.push((r.row, d));
        }
    }
    Ok(Parsed { rows, errors })
}

/// `active`: blank = yes; accepts ya/yes/true/1/aktif and tidak/no/false/0/nonaktif.
fn parse_active(raw: &str) -> Option<bool> {
    match raw.trim().to_lowercase().as_str() {
        "" | "ya" | "yes" | "y" | "true" | "1" | "aktif" => Some(true),
        "tidak" | "no" | "n" | "false" | "0" | "nonaktif" => Some(false),
        _ => None,
    }
}

pub fn parse_questions(bytes: &[u8], filename: &str) -> Result<Parsed<QuestionDraft>, Vec<RowError>> {
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for r in sheet::table(bytes, filename, QUESTION_COLUMNS)? {
        let active = parse_active(r.get(2));
        if active.is_none() {
            errors.push(RowError::new(r.row, "active", "Nilai aktif harus ya atau tidak"));
        }
        let mut field_errors = Errors::default();
        let draft = QuestionDraft::validate(
            r.get(0),
            Some(r.get(1)),
            active.unwrap_or(true),
            &mut field_errors,
        );
        push_errors(&mut errors, r.row, field_errors);
        if let (Some(_), Some(d)) = (active, draft) {
            rows.push((r.row, d));
        }
    }
    Ok(Parsed { rows, errors })
}

/// Org or platform admin; talents get 403 before the upload is read.
fn require_admin(auth: &AuthUser) -> Result<(), ApiError> {
    match auth.role {
        Role::OrgAdmin => auth.require_org_admin().map(|_| ()),
        Role::PlatformAdmin => Ok(()),
        Role::Talent => Err(ApiError::Forbidden),
    }
}

/// A pure parser of one import format.
type Parser<T> = fn(&[u8], &str) -> Result<Parsed<T>, Vec<RowError>>;

/// Reads and parses the uploaded file; `Err(response)` is the 422 report to return as is.
async fn read<T>(
    multipart: Multipart,
    parse: Parser<T>,
) -> Result<Result<(String, Parsed<T>), Response>, ApiError> {
    let Some((filename, bytes)) = sheet::read_upload(multipart).await? else {
        return Ok(Err(report(vec![RowError::new(
            0,
            "file",
            "Berkas wajib diunggah",
        )])));
    };
    Ok(match parse(&bytes, &filename) {
        Ok(parsed) if parsed.errors.is_empty() => Ok((filename, parsed)),
        Ok(parsed) => Err(report(parsed.errors)),
        Err(errors) => Err(report(errors)),
    })
}

fn created(n: usize) -> Response {
    Json(ImportResult { created: n as u32 }).into_response()
}

/// Import pronunciation items (multipart field `file`: .xlsx/.csv, max 5 MB, 1000 rows).
#[utoipa::path(
    operation_id = "import_pronunciation_items",
    post, path = "/v1/pronunciation-items/import", tag = "materials", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", description = "Field `file`: .xlsx atau .csv"),
    responses(
        (status = 200, body = ImportResult),
        (status = 413, body = crate::error::Problem),
        (status = 422, body = ImportReport),
    )
)]
pub async fn import_pronunciation(
    State(state): State<AppState>,
    auth: AuthUser,
    multipart: Multipart,
) -> Result<Response, ApiError> {
    require_admin(&auth)?;
    let (filename, parsed) = match read(multipart, parse_pronunciation).await? {
        Ok(ok) => ok,
        Err(res) => return Ok(res),
    };
    let mut ctx = begin(&state, &auth).await?;
    // Rows whose (kind, text) already exists for this owner (1-based index into `parsed.rows`).
    let kinds: Vec<&str> = parsed.rows.iter().map(|(_, d)| d.kind.as_str()).collect();
    let texts: Vec<&str> = parsed.rows.iter().map(|(_, d)| d.text.as_str()).collect();
    let existing: Vec<i64> = sqlx::query_scalar(
        "SELECT o.ord FROM unnest($2::text[], $3::text[]) WITH ORDINALITY AS o(kind, text, ord)
         WHERE EXISTS (SELECT 1 FROM pronunciation_items p
                       WHERE p.organization_id IS NOT DISTINCT FROM $1
                         AND p.kind = o.kind AND lower(p.text) = lower(o.text))
         ORDER BY o.ord",
    )
    .bind(ctx.owner)
    .bind(&kinds)
    .bind(&texts)
    .fetch_all(&mut *ctx.tx)
    .await?;
    if !existing.is_empty() {
        return Ok(report(
            existing
                .iter()
                .filter_map(|&i| parsed.rows.get(usize::try_from(i - 1).ok()?))
                .map(|(row, _)| RowError::new(*row, "text", "Teks dengan jenis yang sama sudah ada"))
                .collect(),
        ));
    }
    for (_, draft) in &parsed.rows {
        pronunciation::insert(&mut ctx.tx, ctx.owner, draft).await?;
    }
    ctx.audit(
        "pronunciation_item.imported",
        "pronunciation_item",
        None,
        json!({ "count": parsed.rows.len(), "filename": filename }),
    )
    .await?;
    ctx.commit().await?;
    Ok(created(parsed.rows.len()))
}

/// Import items into an exam set the caller owns, appended in file order.
#[utoipa::path(
    operation_id = "import_exam_items",
    post, path = "/v1/exam-sets/{id}/items/import", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body(content_type = "multipart/form-data", description = "Field `file`: .xlsx atau .csv"),
    responses(
        (status = 200, body = ImportResult),
        (status = 404, body = crate::error::Problem),
        (status = 413, body = crate::error::Problem),
        (status = 422, body = ImportReport),
    )
)]
pub async fn import_exam_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    multipart: Multipart,
) -> Result<Response, ApiError> {
    require_admin(&auth)?;
    // 404 for a foreign set before anything about the file is reported.
    let mut ctx = exams::begin_items(&state, &auth, id).await?;
    let (filename, parsed) = match read(multipart, parse_exam_items).await? {
        Ok(ok) => ok,
        Err(res) => return Ok(res),
    };
    let drafts: Vec<ItemDraft> = parsed.rows.into_iter().map(|(_, d)| d).collect();
    exams::append_items(&mut ctx.tx, id, &drafts).await?;
    ctx.audit(
        "exam_item.imported",
        "exam_set",
        Some(id),
        json!({ "count": drafts.len(), "filename": filename }),
    )
    .await?;
    ctx.commit().await?;
    Ok(created(drafts.len()))
}

/// Import interview questions into the caller's list, appended in file order.
#[utoipa::path(
    operation_id = "import_interview_questions",
    post, path = "/v1/interview-questions/import", tag = "materials", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", description = "Field `file`: .xlsx atau .csv"),
    responses(
        (status = 200, body = ImportResult),
        (status = 413, body = crate::error::Problem),
        (status = 422, body = ImportReport),
    )
)]
pub async fn import_questions(
    State(state): State<AppState>,
    auth: AuthUser,
    multipart: Multipart,
) -> Result<Response, ApiError> {
    require_admin(&auth)?;
    let (filename, parsed) = match read(multipart, parse_questions).await? {
        Ok(ok) => ok,
        Err(res) => return Ok(res),
    };
    let mut ctx = begin(&state, &auth).await?;
    interview::question_list(ctx.owner).lock(&mut ctx.tx).await?;
    let drafts: Vec<QuestionDraft> = parsed.rows.into_iter().map(|(_, d)| d).collect();
    interview::append(&mut ctx.tx, ctx.owner, &drafts).await?;
    ctx.audit(
        "interview_question.imported",
        "interview_question",
        None,
        json!({ "count": drafts.len(), "filename": filename }),
    )
    .await?;
    ctx.commit().await?;
    Ok(created(drafts.len()))
}

fn template_response(
    auth: &AuthUser,
    build: fn() -> Result<Vec<u8>, rust_xlsxwriter::XlsxError>,
    filename: &'static str,
) -> Result<Response, ApiError> {
    require_admin(auth)?;
    let bytes = build().map_err(|e| ApiError::Internal(anyhow::anyhow!("template: {e}")))?;
    Ok(sheet::xlsx_attachment(bytes, filename))
}

/// Download the pronunciation import template (.xlsx).
#[utoipa::path(
    operation_id = "download_pronunciation_import_template",
    get, path = "/v1/pronunciation-items/import/template", tag = "materials", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>))
)]
pub async fn pronunciation_template(auth: AuthUser) -> Result<Response, ApiError> {
    template_response(
        &auth,
        build_pronunciation_template,
        "template-impor-pengucapan.xlsx",
    )
}

/// Download the exam item import template (.xlsx).
#[utoipa::path(
    operation_id = "download_exam_item_import_template",
    get, path = "/v1/exam-sets/import/template", tag = "materials", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>))
)]
pub async fn exam_items_template(auth: AuthUser) -> Result<Response, ApiError> {
    template_response(&auth, build_exam_items_template, "template-impor-soal-ujian.xlsx")
}

/// Download the interview question import template (.xlsx).
#[utoipa::path(
    operation_id = "download_interview_question_import_template",
    get, path = "/v1/interview-questions/import/template", tag = "materials", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>))
)]
pub async fn questions_template(auth: AuthUser) -> Result<Response, ApiError> {
    template_response(
        &auth,
        build_questions_template,
        "template-impor-pertanyaan-wawancara.xlsx",
    )
}

fn build_template<const N: usize>(
    sheet_name: &str,
    header: [&str; N],
    examples: &[[&str; N]],
) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet().set_name(sheet_name)?;
    let bold = Format::new().set_bold();
    ws.write_row_with_format(0, 0, header, &bold)?;
    for (i, row) in examples.iter().enumerate() {
        ws.write_row(i as u32 + 1, 0, *row)?;
    }
    for col in 0..N {
        ws.set_column_width(col as u16, 24)?;
    }
    wb.save_to_buffer()
}

fn build_pronunciation_template() -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    build_template(
        "Pengucapan",
        [
            "kind",
            "category",
            "text",
            "ipa",
            "meaning",
            "definition",
            "difficulty",
        ],
        &[
            ["phoneme", "æ", "æ", "æ", "", "Vokal depan rendah", "easy"],
            [
                "word",
                "æ",
                "cat",
                "kæt",
                "kucing",
                "A small domesticated animal",
                "easy",
            ],
            [
                "sentence",
                "i-ɪ",
                "The ship is cheap",
                "ðə ʃɪp ɪz tʃiːp",
                "Kapalnya murah",
                "",
                "medium",
            ],
        ],
    )
}

fn build_exam_items_template() -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    build_template(
        "Soal Ujian",
        ["sentence", "ipa"],
        &[["I would like a cup of tea", "aɪ wʊd laɪk ə kʌp əv tiː"]],
    )
}

fn build_questions_template() -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    build_template(
        "Pertanyaan",
        ["question", "position_tag", "active"],
        &[
            ["Tell me about yourself.", "", "ya"],
            ["Why do you want this role?", "Backend", "ya"],
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(errors: &[RowError]) -> Vec<(u32, &str)> {
        errors.iter().map(|e| (e.row, e.field.as_str())).collect()
    }

    #[test]
    fn pronunciation_csv_with_bom_and_blank_rows() {
        let csv =
            "\u{feff} Kind ,CATEGORY,Text,IPA\n\nKata, æ , cat ,kæt\n , , , \nsentence,i-ɪ,Ship it,ʃɪp ɪt\n";
        let parsed = parse_pronunciation(csv.as_bytes(), "a.csv").unwrap();
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(parsed.rows.len(), 2);
        let (row, d) = &parsed.rows[0];
        assert_eq!(*row, 3);
        assert_eq!(d.kind, PronunciationKind::Word);
        assert_eq!((d.category.as_str(), d.text.as_str()), ("æ", "cat"));
        assert_eq!(d.difficulty, Difficulty::Medium, "blank difficulty defaults");
        assert_eq!(d.meaning, None);
        assert_eq!(parsed.rows[1].0, 5);
    }

    #[test]
    fn pronunciation_rejects_missing_headers() {
        let errs = parse_pronunciation(b"kind,text\nword,cat\n", "a.csv").unwrap_err();
        assert_eq!(
            errs,
            [RowError::new(
                1,
                "header",
                "Kolom wajib: kind, category, text, ipa"
            )]
        );
    }

    #[test]
    fn pronunciation_reports_bad_kind_difficulty_and_empty_ipa() {
        let csv = "kind,category,text,ipa,difficulty\nparagraph,æ,cat,kæt,easy\nword,æ,dog,,extreme\n";
        let parsed = parse_pronunciation(csv.as_bytes(), "a.csv").unwrap();
        assert!(parsed.rows.is_empty());
        assert_eq!(
            fields(&parsed.errors),
            [(2, "kind"), (3, "difficulty"), (3, "ipa")]
        );
    }

    #[test]
    fn pronunciation_reports_duplicates_within_file() {
        let csv = "kind,category,text,ipa\nword,æ,Cat,kæt\nword,æ,cat ,kæt\nsentence,æ,cat,kæt\n";
        let parsed = parse_pronunciation(csv.as_bytes(), "a.csv").unwrap();
        assert_eq!(
            parsed.errors,
            [RowError::new(3, "text", "Teks duplikat dengan baris 2")]
        );
        assert_eq!(parsed.rows.len(), 2, "same text with another kind is fine");
    }

    #[test]
    fn questions_parse_active_flags() {
        let csv = "question,active,posisi\nQ1,,\nQ2,Tidak,Backend\nQ3,ya,\nQ4,mungkin,\n";
        let parsed = parse_questions(csv.as_bytes(), "a.csv").unwrap();
        let got: Vec<(&str, bool, Option<&str>)> = parsed
            .rows
            .iter()
            .map(|(_, q)| (q.question.as_str(), q.active, q.position_tag.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                ("Q1", true, None),
                ("Q2", false, Some("Backend")),
                ("Q3", true, None)
            ]
        );
        assert_eq!(fields(&parsed.errors), [(5, "active")]);
    }

    #[test]
    fn exam_items_require_sentence_and_ipa() {
        let parsed = parse_exam_items("kalimat,ipa\nHello,həˈloʊ\n,x\n".as_bytes(), "a.csv").unwrap();
        assert_eq!(parsed.rows.len(), 1);
        assert_eq!(fields(&parsed.errors), [(3, "sentence")]);
    }

    #[test]
    fn templates_round_trip_through_parsers() {
        let p = parse_pronunciation(&build_pronunciation_template().unwrap(), "t.xlsx").unwrap();
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let kinds: Vec<PronunciationKind> = p.rows.iter().map(|(_, d)| d.kind).collect();
        assert_eq!(
            kinds,
            [
                PronunciationKind::Phoneme,
                PronunciationKind::Word,
                PronunciationKind::Sentence
            ]
        );
        let e = parse_exam_items(&build_exam_items_template().unwrap(), "t.xlsx").unwrap();
        assert!(e.errors.is_empty() && e.rows.len() == 1);
        let q = parse_questions(&build_questions_template().unwrap(), "t.xlsx").unwrap();
        assert!(q.errors.is_empty() && q.rows.len() == 2);
    }
}
