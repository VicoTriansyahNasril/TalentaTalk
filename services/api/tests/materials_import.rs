//! Material imports (pronunciation items, exam items, interview questions) and templates.
mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::TestCtx;
use rust_xlsxwriter::Workbook;
use serde_json::{Value, json};

const BOUNDARY: &str = "----talentatalk-test-boundary";

fn multipart(filename: &str, content: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(content);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

async fn upload(ctx: &TestCtx, uri: &str, auth: &str, filename: &str, content: &[u8]) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header("authorization", auth)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(multipart(filename, content)))
        .unwrap();
    let (status, _, body) = ctx.send(req).await;
    (status, body)
}

async fn pronunciation_texts(ctx: &TestCtx, auth: &str, query: &str) -> Vec<String> {
    let (status, body) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation-items?limit=100&{query}"),
            auth,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut t: Vec<String> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["text"].as_str().unwrap().to_owned())
        .collect();
    t.sort();
    t
}

#[tokio::test]
async fn import_pronunciation_xlsx_creates_items() {
    let Some(ctx) = common::setup().await else { return };
    let (org, auth) = ctx.org_admin("Acme").await;
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_row(0, 0, ["Jenis", "Kategori", "Teks", "IPA", "Arti", "Kesulitan"])
        .unwrap();
    ws.write_row(1, 0, ["kata", "æ", "cat", "kæt", "kucing", "mudah"])
        .unwrap();
    ws.write_row(2, 0, ["sentence", "i-ɪ", "Ship it", "ʃɪp ɪt", "", ""])
        .unwrap();
    let bytes = wb.save_to_buffer().unwrap();

    let (status, body) = upload(
        &ctx,
        "/v1/pronunciation-items/import",
        &auth,
        "materi.xlsx",
        &bytes,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["created"], 2);
    assert_eq!(
        pronunciation_texts(&ctx, &auth, "scope=organization").await,
        ["Ship it", "cat"]
    );
    let (_, page) = ctx
        .call(Method::GET, "/v1/pronunciation-items?kind=word", &auth, None)
        .await;
    let cat = &page["items"][0];
    assert_eq!(cat["difficulty"], "easy");
    assert_eq!(cat["meaning"], "kucing");
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE organization_id = $1 AND action = 'pronunciation_item.imported'",
    )
    .bind(org)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    assert_eq!(audits, 1);
    ctx.cleanup().await;
}

#[tokio::test]
async fn import_with_existing_text_reports_row_and_inserts_nothing() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let (_, root) = ctx.platform_admin().await;
    let (status, _) = ctx
        .call(
            Method::POST,
            "/v1/pronunciation-items",
            &auth,
            Some(json!({"kind": "word", "category": "æ", "text": "Cat", "ipa": "kæt"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    // A global "dog" does not block an organization's own "dog".
    let (status, _) = ctx
        .call(
            Method::POST,
            "/v1/pronunciation-items",
            &root,
            Some(json!({"kind": "word", "category": "ɒ", "text": "dog", "ipa": "dɒg"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    let csv = "kind,category,text,ipa\nword,ɒ,dog,dɒg\nword,æ,CAT,kæt\nword,æ,bat,\nword,æ,hat,hæt\nword,æ,hat,hæt\n";
    let (status, body) = upload(
        &ctx,
        "/v1/pronunciation-items/import",
        &auth,
        "materi.csv",
        csv.as_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    // Format errors are reported first; the existing-text check runs once the file is clean.
    let errors: Vec<(i64, &str)> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["row"].as_i64().unwrap(), e["field"].as_str().unwrap()))
        .collect();
    assert_eq!(errors, [(4, "ipa"), (6, "text")]);

    let csv = "kind,category,text,ipa\nword,ɒ,dog,dɒg\nword,æ,CAT,kæt\n";
    let (status, body) = upload(
        &ctx,
        "/v1/pronunciation-items/import",
        &auth,
        "materi.csv",
        csv.as_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        body["errors"],
        json!([{"row": 3, "field": "text", "message": "Teks dengan jenis yang sama sudah ada"}])
    );
    assert_eq!(
        pronunciation_texts(&ctx, &auth, "scope=organization").await,
        ["Cat"],
        "nothing inserted"
    );
    ctx.cleanup().await;
}

#[tokio::test]
async fn import_exam_items_appends_in_file_order() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let (_, auth_b) = ctx.org_admin("Beta").await;
    let (_, set) = ctx
        .call(
            Method::POST,
            "/v1/exam-sets",
            &auth,
            Some(json!({"category": "Umum", "title": "Ujian"})),
        )
        .await;
    let set = set["id"].as_str().unwrap();
    ctx.call(
        Method::POST,
        &format!("/v1/exam-sets/{set}/items"),
        &auth,
        Some(json!({"sentence": "first", "ipa": "x"})),
    )
    .await;
    let uri = format!("/v1/exam-sets/{set}/items/import");
    let csv = "\u{feff}Kalimat,IPA\nsecond,x\n\nthird,y\n";
    let (status, body) = upload(&ctx, &uri, &auth, "soal.csv", csv.as_bytes()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["created"], 2);
    let (_, detail) = ctx
        .call(Method::GET, &format!("/v1/exam-sets/{set}"), &auth, None)
        .await;
    let got: Vec<(String, i64)> = detail["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["sentence"].as_str().unwrap().to_owned(),
                i["position"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [("first".into(), 1), ("second".into(), 2), ("third".into(), 3)]
    );
    // Another organization's admin cannot import into this set.
    let (status, _) = upload(&ctx, &uri, &auth_b, "soal.csv", csv.as_bytes()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    ctx.cleanup().await;
}

#[tokio::test]
async fn import_questions_appends_after_existing() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    ctx.call(
        Method::POST,
        "/v1/interview-questions",
        &auth,
        Some(json!({"question": "Q0"})),
    )
    .await;
    let csv = "question,position_tag,active\nQ1,Backend,ya\nQ2,,tidak\n";
    let (status, body) = upload(
        &ctx,
        "/v1/interview-questions/import",
        &auth,
        "q.csv",
        csv.as_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["created"], 2);
    let (_, list) = ctx
        .call(Method::GET, "/v1/interview-questions", &auth, None)
        .await;
    let got: Vec<(String, i64, bool)> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            (
                q["question"].as_str().unwrap().to_owned(),
                q["position"].as_i64().unwrap(),
                q["active"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("Q0".into(), 1, true),
            ("Q1".into(), 2, true),
            ("Q2".into(), 3, false)
        ]
    );
    let (status, body) = upload(
        &ctx,
        "/v1/interview-questions/import",
        &auth,
        "q.csv",
        b"question,active\nQ3,mungkin\n",
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    ctx.cleanup().await;
}

#[tokio::test]
async fn platform_import_creates_global_items() {
    let Some(ctx) = common::setup().await else { return };
    let (_, root) = ctx.platform_admin().await;
    let (_, auth) = ctx.org_admin("Acme").await;
    let csv = "kind,category,text,ipa\nphoneme,æ,æ,æ\n";
    let (status, body) = upload(
        &ctx,
        "/v1/pronunciation-items/import",
        &root,
        "g.csv",
        csv.as_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, page) = ctx
        .call(Method::GET, "/v1/pronunciation-items?scope=global", &auth, None)
        .await;
    assert_eq!(page["items"][0]["scope"], "global");
    assert_eq!(page["items"][0]["text"], "æ");
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE organization_id IS NULL AND action = 'pronunciation_item.imported'",
    )
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    assert_eq!(audits, 1);
    ctx.cleanup().await;
}

#[tokio::test]
async fn material_templates_download() {
    let Some(ctx) = common::setup().await else { return };
    let (org, auth) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    for uri in [
        "/v1/pronunciation-items/import/template",
        "/v1/exam-sets/import/template",
        "/v1/interview-questions/import/template",
    ] {
        let req = Request::builder()
            .uri(uri)
            .header("authorization", &auth)
            .body(Body::empty())
            .unwrap();
        let (status, headers, bytes) = ctx.raw(req).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(
            headers[header::CONTENT_DISPOSITION]
                .to_str()
                .unwrap()
                .contains(".xlsx")
        );
        assert_eq!(&bytes[..2], b"PK", "xlsx is a zip archive");
        let (status, _) = ctx.call(Method::GET, uri, &talent, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    ctx.cleanup().await;
}
