//! `GET /v1/ws` over a real TCP listener with a WebSocket client.

mod common;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use talentatalk_api::{
    auth::jwt::Role,
    realtime::{self, Event},
};
use tokio::net::TcpStream;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest, protocol::frame::coding::CloseCode},
};
use uuid::Uuid;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn serve(ctx: &common::TestCtx) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = ctx.router.clone();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    format!("ws://{addr}/v1/ws")
}

async fn open(url: &str, auth: Option<&str>) -> Result<Socket, tokio_tungstenite::tungstenite::Error> {
    let mut req = url.into_client_request().unwrap();
    if let Some(auth) = auth {
        req.headers_mut().insert("authorization", auth.parse().unwrap());
    }
    let (mut socket, _) = connect_async(req).await?;
    let ready = next_json(&mut socket).await.expect("ready message");
    assert_eq!(ready["type"], "ready");
    Ok(socket)
}

/// Next JSON text message within 3 s (pings are skipped).
async fn next_json(socket: &mut Socket) -> Option<Value> {
    loop {
        match tokio::time::timeout(Duration::from_secs(3), socket.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => return Some(serde_json::from_str(&t).unwrap()),
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => {}
            _ => return None,
        }
    }
}

async fn user_id(ctx: &common::TestCtx, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(&ctx.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn upgrade_requires_a_valid_token() {
    let Some(ctx) = common::setup().await else { return };
    let url = serve(&ctx).await;
    for auth in [None, Some("Bearer nope")] {
        match open(&url, auth).await {
            Err(tokio_tungstenite::tungstenite::Error::Http(res)) => {
                assert_eq!(res.status(), StatusCode::UNAUTHORIZED)
            }
            other => panic!("expected 401, got {:?}", other.map(|_| ())),
        }
    }
    ctx.cleanup().await;
}

#[tokio::test]
async fn events_reach_only_their_user() {
    let Some(ctx) = common::setup().await else { return };
    let url = serve(&ctx).await;
    let (org, _) = ctx.org_admin("Org A").await;
    let a = ctx.talent(org, "a@a.test").await;
    let b = ctx.talent(org, "b@a.test").await;
    let mut sock_a = open(&url, Some(&a)).await.unwrap();
    let mut sock_b = open(&url, Some(&b)).await.unwrap();

    let session_id = Uuid::now_v7();
    realtime::publish(
        &ctx.state,
        user_id(&ctx, "a@a.test").await,
        &Event::ExamSessionCompleted { session_id },
    )
    .await;
    let got = next_json(&mut sock_a).await.expect("event for A");
    assert_eq!(
        got,
        json!({"type": "exam_session.completed", "session_id": session_id})
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(300), sock_b.next())
            .await
            .is_err(),
        "B must not receive A's event"
    );
    sock_a.close(None).await.unwrap();
    ctx.cleanup().await;
}

#[tokio::test]
async fn scoring_an_attempt_is_pushed() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_scorer(common::FakeScorer::ok());
    let url = serve(&ctx).await;
    let (org, admin) = ctx.org_admin("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    let item = ctx.practice_item(&admin, "think", "θ ɪ ŋ k").await;
    let mut socket = open(&url, Some(&talent)).await.unwrap();
    let (status, attempt) = ctx
        .submit_attempt(&talent, Some(&item), Some(&common::wav()))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    ctx.drain_jobs().await;
    let event = next_json(&mut socket).await.expect("attempt event");
    assert_eq!(event["type"], "attempt.updated");
    assert_eq!(event["attempt_id"], attempt["id"]);
    assert_eq!(event["status"], "done");
    assert_eq!(event["score"], 75.0);
    ctx.cleanup().await;
}

#[tokio::test]
async fn finishing_an_exam_by_job_is_pushed() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_scorer(common::FakeScorer::ok());
    let url = serve(&ctx).await;
    let (org, admin) = ctx.org_admin("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    let set = ctx
        .exam_set(&admin, "Umum", "Ujian 1", &[("I think so.", "aɪ θɪŋk soʊ")])
        .await;
    let (_, session) = ctx
        .call(
            Method::POST,
            "/v1/exam-sessions",
            &talent,
            Some(json!({"exam_set_id": set})),
        )
        .await;
    let id = session["id"].as_str().unwrap().to_owned();
    ctx.answer(&talent, &id, 1, Some(&common::wav())).await;
    ctx.call(
        Method::POST,
        &format!("/v1/exam-sessions/{id}/finish"),
        &talent,
        None,
    )
    .await;
    let mut socket = open(&url, Some(&talent)).await.unwrap();
    ctx.drain_jobs().await;
    let mut types = Vec::new();
    while let Some(event) = next_json(&mut socket).await {
        types.push(event["type"].as_str().unwrap().to_owned());
        if event["type"] == "exam_session.completed" {
            assert_eq!(event["session_id"], id.as_str());
            break;
        }
    }
    assert_eq!(types, ["attempt.updated", "exam_session.completed"]);
    ctx.cleanup().await;
}

#[tokio::test]
async fn socket_closes_when_the_token_expires() {
    let Some(ctx) = common::setup().await else { return };
    let url = serve(&ctx).await;
    let (org, _) = ctx.org_admin("Org A").await;
    ctx.talent(org, "t@a.test").await;
    let user = user_id(&ctx, "t@a.test").await;
    let token = ctx
        .state
        .jwt
        .issue_with_ttl(user, Some(org), Role::Talent, 1)
        .unwrap();
    let mut socket = open(&url, Some(&common::bearer(&token))).await.unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Close(frame))) => return frame.map(|f| f.code),
                Some(Ok(_)) => {}
                _ => return None,
            }
        }
    })
    .await
    .expect("closed in time");
    assert_eq!(closed, Some(CloseCode::from(4001)));
    let _ = socket.send(Message::Close(None)).await;
    ctx.cleanup().await;
}

#[tokio::test]
async fn conversation_reply_is_streamed() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_conversation_ai(common::FakeConversationAi::new());
    let url = serve(&ctx).await;
    let (org, admin) = ctx.org_admin("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    let topic = ctx.topic(&admin, "Remote work", "beginner").await;
    let (_, session) = ctx
        .call(
            Method::POST,
            "/v1/conversations",
            &talent,
            Some(json!({"kind": "conversation", "topic_id": topic})),
        )
        .await;
    let id = session["id"].as_str().unwrap().to_owned();
    let mut socket = open(&url, Some(&talent)).await.unwrap();
    let (_, turn) = ctx.send_turn(&talent, &id, None, Some(&common::wav())).await;
    ctx.drain_jobs().await;

    let transcript = next_json(&mut socket).await.unwrap();
    assert_eq!(transcript["type"], "conversation.transcript");
    assert_eq!(transcript["turn"]["text"], "I worked on payments.");
    let mut text = String::new();
    loop {
        let event = next_json(&mut socket).await.expect("reply events");
        match event["type"].as_str().unwrap() {
            "conversation.delta" => {
                assert_eq!(event["reply_to"], turn["id"]);
                text.push_str(event["delta"].as_str().unwrap());
            }
            "conversation.reply" => {
                assert_eq!(event["session_id"], id.as_str());
                assert_eq!(event["user_turn"]["status"], "done");
                assert_eq!(event["assistant_turn"]["text"], text.trim());
                break;
            }
            other => panic!("unexpected {other}"),
        }
    }
    assert_eq!(text, "Nice. Tell me more.");

    ctx.call(
        Method::POST,
        &format!("/v1/conversations/{id}/end"),
        &talent,
        None,
    )
    .await;
    ctx.drain_jobs().await;
    let done = next_json(&mut socket).await.unwrap();
    assert_eq!(done, json!({"type": "conversation.completed", "session_id": id}));
    ctx.cleanup().await;
}
