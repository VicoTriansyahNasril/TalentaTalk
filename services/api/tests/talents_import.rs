mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::{TestCtx, bearer};
use rust_xlsxwriter::Workbook;

const PW: &str = "rahasia-123";
const BOUNDARY: &str = "----talentatalk-test-boundary";

async fn org_admin(ctx: &TestCtx) -> (uuid::Uuid, String) {
    let org = ctx.create_org("Acme").await;
    ctx.create_user("admin@acme.test", PW, Some((org, "org_admin")), false)
        .await;
    (org, bearer(&ctx.token("admin@acme.test", PW).await))
}

fn multipart(filename: &str, content: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(content);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

async fn upload(
    ctx: &TestCtx,
    auth: &str,
    filename: &str,
    content: &[u8],
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method(Method::POST)
        .uri("/v1/talents/import")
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

async fn talent_count(ctx: &TestCtx, org: uuid::Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM org_memberships WHERE organization_id = $1 AND role = 'talent'")
        .bind(org)
        .fetch_one(&ctx.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn import_xlsx_creates_talents() {
    let Some(ctx) = common::setup().await else { return };
    let (org, auth) = org_admin(&ctx).await;
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_row(0, 0, ["Name", "Email", "Password"]).unwrap();
    ws.write_row(1, 0, ["Budi", "Budi@Acme.test", "rahasia-satu"])
        .unwrap();
    ws.write_row(2, 0, ["Sari", "sari@acme.test", "rahasia-dua"])
        .unwrap();
    let bytes = wb.save_to_buffer().unwrap();

    let (status, body) = upload(&ctx, &auth, "talenta.xlsx", &bytes).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["created"], 2);
    assert_eq!(talent_count(&ctx, org).await, 2);
    ctx.login("budi@acme.test", "rahasia-satu").await;
    ctx.cleanup().await;
}

#[tokio::test]
async fn import_with_existing_email_reports_row_and_inserts_nothing() {
    let Some(ctx) = common::setup().await else { return };
    let (org, auth) = org_admin(&ctx).await;
    ctx.create_user("taken@acme.test", PW, Some((org, "talent")), false)
        .await;
    let csv = "\u{feff}name,email,password\nBudi,budi@acme.test,rahasia-satu\n,,\nTaken,TAKEN@acme.test,rahasia-dua\nPendek,pendek@acme.test,123\n";
    let (status, body) = upload(&ctx, &auth, "talenta.CSV", csv.as_bytes()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let errors = body["errors"].as_array().unwrap();
    let pairs: Vec<(u64, &str)> = errors
        .iter()
        .map(|e| (e["row"].as_u64().unwrap(), e["field"].as_str().unwrap()))
        .collect();
    assert_eq!(pairs, [(4, "email"), (5, "password")]);
    assert_eq!(errors[0]["message"], "Email sudah terdaftar di organisasi ini");
    assert_eq!(talent_count(&ctx, org).await, 1);
    ctx.cleanup().await;
}

#[tokio::test]
async fn import_does_not_reveal_other_org_emails() {
    let Some(ctx) = common::setup().await else { return };
    let (org, auth) = org_admin(&ctx).await;
    let other = ctx.create_org("Other").await;
    ctx.create_user("taken@other.test", PW, Some((other, "talent")), false)
        .await;
    let csv = "name,email,password\nBudi,budi@acme.test,rahasia-satu\nTaken,TAKEN@other.test,rahasia-dua\n";
    let (status, body) = upload(&ctx, &auth, "talenta.csv", csv.as_bytes()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.get("errors").is_none(), "no row-level detail: {body}");
    let text = body.to_string();
    assert!(
        !text.contains("taken@other.test") && !text.contains("\"row\""),
        "{text}"
    );
    assert_eq!(talent_count(&ctx, org).await, 0);
    ctx.cleanup().await;
}

#[tokio::test]
async fn template_downloads_xlsx() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = org_admin(&ctx).await;
    let req = Request::builder()
        .uri("/v1/talents/import/template")
        .header("authorization", &auth)
        .body(Body::empty())
        .unwrap();
    let (status, headers, bytes) = ctx.raw(req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::CONTENT_TYPE],
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains(".xlsx")
    );
    assert_eq!(&bytes[..2], b"PK", "xlsx is a zip archive");
    ctx.cleanup().await;
}

#[tokio::test]
async fn import_rejects_over_size_limit_and_unknown_format() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = org_admin(&ctx).await;
    let big = vec![b'a'; 5 * 1024 * 1024 + 1];
    let (status, _) = upload(&ctx, &auth, "big.csv", &big).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, body) = upload(&ctx, &auth, "talenta.pdf", b"%PDF").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["errors"][0]["field"], "file");
    ctx.cleanup().await;
}
