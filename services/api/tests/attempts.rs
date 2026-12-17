//! Pronunciation attempt upload, history, detail and audio download.
mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use common::wav;
use talentatalk_api::audio::{MAX_AUDIO_BYTES, encode_wav, tone_wav};

#[tokio::test]
async fn submit_queues_attempt_and_job() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;

    let (status, body) = ctx.submit_attempt(&talent, Some(&item), Some(&wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["status"], "queued");
    assert_eq!(body["item_id"], item.as_str());
    assert_eq!(body["kind"], "word");
    assert_eq!(body["target_text"], "think");
    assert_eq!(body["target_ipa"], "θɪŋk");
    assert_eq!(body["duration_ms"], 1000);
    assert!(body["score"].is_null() && body["phonemes"].is_null());

    let id = body["id"].as_str().unwrap();
    let job: (String, serde_json::Value, String) =
        sqlx::query_as("SELECT kind, payload, status::text FROM jobs WHERE organization_id = $1")
            .bind(org)
            .fetch_one(&ctx.owner)
            .await
            .unwrap();
    assert_eq!(job.0, "pronunciation.score");
    assert_eq!(job.1["attempt_id"], id);
    assert_eq!(job.2, "queued");
    assert_eq!(ctx.count("SELECT count(*) FROM pronunciation_audio").await, 1);

    // An org admin can practise too.
    let (status, _) = ctx.submit_attempt(&admin, Some(&item), Some(&wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    ctx.cleanup().await;
}

/// (item_id, audio, field expected in the 422).
type Case<'a> = (Option<&'a str>, Option<Vec<u8>>, &'a str);

#[tokio::test]
async fn invalid_audio_is_rejected_and_nothing_stored() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;

    let stereo = encode_wav(&vec![0; 32_000], 16_000, 2, 16);
    let cases: Vec<Case> = vec![
        (Some(item.as_str()), Some(b"not audio at all".to_vec()), "audio"),
        (Some(item.as_str()), Some(stereo), "audio"),
        (Some(item.as_str()), Some(tone_wav(100, 16_000)), "audio"),
        (Some(item.as_str()), Some(tone_wav(16_000, 16_000)), "audio"),
        (Some(item.as_str()), None, "audio"),
        (Some("not-a-uuid"), Some(wav()), "item_id"),
        (None, Some(wav()), "item_id"),
    ];
    for (item_id, audio, field) in cases {
        let (status, body) = ctx.submit_attempt(&talent, item_id, audio.as_deref()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["errors"][0]["field"], field, "{body}");
    }
    assert_eq!(ctx.count("SELECT count(*) FROM pronunciation_attempts").await, 0);
    assert_eq!(ctx.count("SELECT count(*) FROM jobs").await, 0);
    ctx.cleanup().await;
}

#[tokio::test]
async fn oversized_audio_is_413() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    let big = vec![0u8; MAX_AUDIO_BYTES + 1];
    let (status, _) = ctx.submit_attempt(&talent, Some(&item), Some(&big)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(ctx.count("SELECT count(*) FROM pronunciation_attempts").await, 0);
    ctx.cleanup().await;
}

#[tokio::test]
async fn unknown_or_foreign_item_is_not_found() {
    let Some(ctx) = common::setup().await else { return };
    let (org_a, _) = ctx.org_admin("Acme").await;
    let (_, admin_b) = ctx.org_admin("Beta").await;
    let talent = ctx.talent(org_a, "t@acme.test").await;
    let foreign = ctx.practice_item(&admin_b, "think", "θɪŋk").await;
    for id in [foreign, uuid::Uuid::now_v7().to_string()] {
        let (status, _) = ctx.submit_attempt(&talent, Some(&id), Some(&wav())).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    ctx.cleanup().await;
}

#[tokio::test]
async fn global_item_can_be_practised() {
    let Some(ctx) = common::setup().await else { return };
    let (org, _) = ctx.org_admin("Acme").await;
    let (_, root) = ctx.platform_admin().await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&root, "ship", "ʃɪp").await;
    let (status, body) = ctx.submit_attempt(&talent, Some(&item), Some(&wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["target_ipa"], "ʃɪp");
    ctx.cleanup().await;
}

#[tokio::test]
async fn platform_admin_cannot_submit() {
    let Some(ctx) = common::setup().await else { return };
    let (_, root) = ctx.platform_admin().await;
    let item = ctx.practice_item(&root, "ship", "ʃɪp").await;
    let (status, _) = ctx.submit_attempt(&root, Some(&item), Some(&wav())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = ctx
        .call(Method::GET, "/v1/pronunciation/attempts", &root, None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    ctx.cleanup().await;
}

#[tokio::test]
async fn other_users_attempt_is_not_found() {
    let Some(ctx) = common::setup().await else { return };
    let (org_a, admin_a) = ctx.org_admin("Acme").await;
    let (org_b, _) = ctx.org_admin("Beta").await;
    let owner = ctx.talent(org_a, "t1@acme.test").await;
    let colleague = ctx.talent(org_a, "t2@acme.test").await;
    let stranger = ctx.talent(org_b, "t3@beta.test").await;
    let item = ctx.practice_item(&admin_a, "think", "θɪŋk").await;
    let (_, body) = ctx.submit_attempt(&owner, Some(&item), Some(&wav())).await;
    let id = body["id"].as_str().unwrap();

    for auth in [&colleague, &stranger, &admin_a] {
        for uri in [
            format!("/v1/pronunciation/attempts/{id}"),
            format!("/v1/pronunciation/attempts/{id}/audio"),
        ] {
            let (status, _) = ctx.call(Method::GET, &uri, auth, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }
        let (status, list) = ctx
            .call(Method::GET, "/v1/pronunciation/attempts", auth, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(list["items"].as_array().unwrap().len(), 0);
    }
    let (status, own) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation/attempts/{id}"),
            &owner,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(own["id"], id);
    ctx.cleanup().await;
}

#[tokio::test]
async fn history_lists_own_attempts_by_item() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let think = ctx.practice_item(&admin, "think", "θɪŋk").await;
    let ship = ctx.practice_item(&admin, "ship", "ʃɪp").await;
    let mut think_ids = Vec::new();
    for _ in 0..3 {
        let (_, body) = ctx.submit_attempt(&talent, Some(&think), Some(&wav())).await;
        think_ids.push(body["id"].as_str().unwrap().to_owned());
    }
    ctx.submit_attempt(&talent, Some(&ship), Some(&wav())).await;

    let (_, page) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation/attempts?item_id={think}&limit=2"),
            &talent,
            None,
        )
        .await;
    let ids: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![think_ids[2].as_str(), think_ids[1].as_str()]);
    let cursor = page["next_cursor"].as_str().unwrap();
    let (_, page) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation/attempts?item_id={think}&limit=2&cursor={cursor}"),
            &talent,
            None,
        )
        .await;
    assert_eq!(page["items"][0]["id"], think_ids[0].as_str());
    assert!(page["next_cursor"].is_null());

    let (_, all) = ctx
        .call(Method::GET, "/v1/pronunciation/attempts", &talent, None)
        .await;
    assert_eq!(all["items"].as_array().unwrap().len(), 4);
    ctx.cleanup().await;
}

#[tokio::test]
async fn audio_download_returns_original_bytes() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    let audio = tone_wav(700, 22_050);
    let (_, body) = ctx.submit_attempt(&talent, Some(&item), Some(&audio)).await;
    let id = body["id"].as_str().unwrap();
    let req = Request::builder()
        .uri(format!("/v1/pronunciation/attempts/{id}/audio"))
        .header("authorization", &talent)
        .body(Body::empty())
        .unwrap();
    let (status, headers, bytes) = ctx.raw(req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "audio/wav");
    assert_eq!(bytes, audio);
    ctx.cleanup().await;
}

#[tokio::test]
async fn submissions_are_rate_limited() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    let audio = wav();
    for _ in 0..20 {
        let (status, _) = ctx.submit_attempt(&talent, Some(&item), Some(&audio)).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }
    let req = Request::builder()
        .method(Method::GET)
        .uri("/v1/pronunciation/attempts")
        .header("authorization", &talent)
        .body(Body::empty())
        .unwrap();
    let (status, _, _) = ctx.send(req).await;
    assert_eq!(status, StatusCode::OK, "reads are not limited");
    let (status, _) = ctx.submit_attempt(&talent, Some(&item), Some(&audio)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    ctx.cleanup().await;
}

#[tokio::test]
async fn audio_goes_to_object_store() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_scorer(common::FakeScorer::ok());
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    let audio = tone_wav(700, 22_050);
    let (status, body) = ctx.submit_attempt(&talent, Some(&item), Some(&audio)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let id = body["id"].as_str().unwrap();

    let (user, key, inline): (uuid::Uuid, Option<String>, Option<Vec<u8>>) = sqlx::query_as(
        "SELECT user_id, object_key, data FROM pronunciation_audio WHERE attempt_id = $1::uuid",
    )
    .bind(id)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    assert!(inline.is_none(), "bytes are not kept in Postgres");
    let expected = format!("audio/pronunciation/{org}/{user}/{id}.wav");
    assert_eq!(key.as_deref(), Some(expected.as_str()));
    assert_eq!(ctx.store.keys(), std::slice::from_ref(&expected));
    assert_eq!(ctx.store.content_type(&expected).as_deref(), Some("audio/wav"));

    // The scoring job reads the clip from the store.
    assert_eq!(ctx.drain_jobs().await, 1);
    let (status, body) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation/attempts/{id}"),
            &talent,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "done", "{body}");
    ctx.cleanup().await;
}

#[tokio::test]
async fn audio_stored_before_m7_is_still_served() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    let (_, body) = ctx.submit_attempt(&talent, Some(&item), Some(&wav())).await;
    let id = body["id"].as_str().unwrap();
    // Simulate a pre-M7 row: bytes inline, no object.
    let legacy = tone_wav(500, 16_000);
    sqlx::query("UPDATE pronunciation_audio SET data = $2, object_key = NULL WHERE attempt_id = $1::uuid")
        .bind(id)
        .bind(&legacy)
        .execute(&ctx.owner)
        .await
        .unwrap();
    let req = Request::builder()
        .uri(format!("/v1/pronunciation/attempts/{id}/audio"))
        .header("authorization", &talent)
        .body(Body::empty())
        .unwrap();
    let (status, _, bytes) = ctx.raw(req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, legacy);
    ctx.cleanup().await;
}

#[tokio::test]
async fn store_outage_fails_submission_without_rows() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    ctx.store.set_failing(true);
    let (status, body) = ctx.submit_attempt(&talent, Some(&item), Some(&wav())).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(body["detail"].as_str().unwrap().contains("tidak tersedia"));
    assert_eq!(ctx.count("SELECT count(*) FROM pronunciation_attempts").await, 0);
    assert_eq!(ctx.count("SELECT count(*) FROM jobs").await, 0);
    ctx.store.set_failing(false);

    // A missing object reads as a missing recording.
    let (_, body) = ctx.submit_attempt(&talent, Some(&item), Some(&wav())).await;
    let id = body["id"].as_str().unwrap();
    for key in ctx.store.keys() {
        talentatalk_api::storage::ObjectStore::delete(ctx.store.as_ref(), &key)
            .await
            .unwrap();
    }
    let req = Request::builder()
        .uri(format!("/v1/pronunciation/attempts/{id}/audio"))
        .header("authorization", &talent)
        .body(Body::empty())
        .unwrap();
    assert_eq!(ctx.raw(req).await.0, StatusCode::NOT_FOUND);
    ctx.cleanup().await;
}
