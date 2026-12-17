//! Integration-test harness: one fresh database per test, migrated as the owner, with the
//! API connected as the restricted runtime role (exactly like production).
//!
//! Requires `TEST_DATABASE_URL` (a superuser connection, e.g. to the `postgres` database)
//! and `TEST_REDIS_URL`. When `TEST_DATABASE_URL` is unset the tests print "skipped" and pass.
#![allow(dead_code)]

use std::sync::OnceLock;

use axum::{
    Router,
    body::Body,
    extract::connect_info::MockConnectInfo,
    http::{HeaderMap, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::{
    AssertSqlSafe, Connection, Executor, PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use talentatalk_api::{auth::password, config::Config, router, state::AppState};
use tokio::sync::Mutex;
use tower::ServiceExt;
use uuid::Uuid;

/// Dedicated login role for tests, so running tests never touches the dev runtime role.
pub const APP_ROLE: &str = "tt_test_app";
pub const APP_PASSWORD: &str = "test-app-password";

/// Serializes CREATE DATABASE / CREATE ROLE across tests in this binary
/// (both are cluster-wide and race when run concurrently).
fn setup_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub struct TestCtx {
    pub owner: PgPool,
    pub app: PgPool,
    pub state: AppState,
    pub router: Router,
    pub db_name: String,
    /// The in-memory object store behind `state.store`.
    pub store: std::sync::Arc<talentatalk_api::storage::MemoryStore>,
    admin_url: String,
}

pub async fn setup() -> Option<TestCtx> {
    let Ok(admin_url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("skipped: TEST_DATABASE_URL unset");
        return None;
    };
    let redis_url = std::env::var("TEST_REDIS_URL").unwrap_or_else(|_| "redis://localhost:56380".into());
    let db_name = format!("tt_test_{}", Uuid::now_v7().simple());

    {
        let _guard = setup_lock().lock().await;
        let mut admin = PgConnection::connect(&admin_url)
            .await
            .expect("connect TEST_DATABASE_URL");
        // Cross-process safety too (several test binaries run in parallel under `cargo test`).
        admin.execute("SELECT pg_advisory_lock(7012026)").await.unwrap();
        admin
            .execute(AssertSqlSafe(format!("CREATE DATABASE {db_name}")))
            .await
            .unwrap();
        admin
            .execute(AssertSqlSafe(
                format!(
                    "DO $$ BEGIN
                       IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname='app_runtime') THEN CREATE ROLE app_runtime NOLOGIN; END IF;
                       IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname='app_platform') THEN CREATE ROLE app_platform NOLOGIN; END IF;
                       IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname='{APP_ROLE}') THEN
                         CREATE ROLE {APP_ROLE} LOGIN NOSUPERUSER NOBYPASSRLS PASSWORD '{APP_PASSWORD}';
                       END IF;
                     END $$;"
                ),
            ))
            .await
            .unwrap();
        admin
            .execute(AssertSqlSafe(format!(
                "GRANT app_runtime TO {APP_ROLE} WITH INHERIT TRUE"
            )))
            .await
            .unwrap();
        admin
            .execute(AssertSqlSafe(format!(
                "GRANT app_platform TO {APP_ROLE} WITH INHERIT FALSE, SET TRUE"
            )))
            .await
            .unwrap();
        admin.execute("SELECT pg_advisory_unlock(7012026)").await.unwrap();
    }

    let base: PgConnectOptions = admin_url.parse().unwrap();
    let owner = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(base.clone().database(&db_name))
        .await
        .unwrap();
    sqlx::migrate!("./migrations")
        .run(&owner)
        .await
        .expect("migrations");
    let app = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(base.database(&db_name).username(APP_ROLE).password(APP_PASSWORD))
        .await
        .unwrap();

    let keys = talentatalk_api::auth::jwt::generate_pem_pair().unwrap();
    let config = Config {
        addr: "127.0.0.1:0".parse().unwrap(),
        database_url: String::new(),
        migration_database_url: None,
        redis_url,
        ai_grpc_url: "http://127.0.0.1:1".into(),
        cors_origins: vec!["http://localhost:5174".into()],
        migrate_on_start: false,
        jwt_private_key_pem: keys.0,
        jwt_public_key_pem: keys.1,
        cookie_secure: true,
        trust_proxy: false,
        redis_namespace: db_name.clone(),
        job_runner_enabled: false,
        job_concurrency: 4,
        retention: Default::default(),
        metrics_token: None,
        storage: talentatalk_api::storage::StorageConfig::memory(),
    };
    let store = std::sync::Arc::new(talentatalk_api::storage::MemoryStore::default());
    let state = AppState::with_pool(&config, app.clone())
        .unwrap()
        .with_store(store.clone());
    let router = router(state.clone(), &config)
        .layer(MockConnectInfo(std::net::SocketAddr::from(([10, 0, 0, 1], 4000))));
    Some(TestCtx {
        owner,
        app,
        state,
        router,
        db_name,
        store,
        admin_url,
    })
}

impl TestCtx {
    /// Best-effort cleanup; leaked databases only cost disk in throwaway CI containers.
    pub async fn cleanup(self) {
        self.owner.close().await;
        self.app.close().await;
        if let Ok(mut admin) = PgConnection::connect(&self.admin_url).await {
            let _ = admin
                .execute(AssertSqlSafe(format!(
                    "DROP DATABASE IF EXISTS {} WITH (FORCE)",
                    self.db_name
                )))
                .await;
        }
    }

    /// Sends one request through the router; returns status, headers and the JSON body
    /// (`Value::Null` when the body is empty or not JSON).
    pub async fn request(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let req = match body {
            Some(json) => req
                .header("content-type", "application/json")
                .body(Body::from(json.to_string()))
                .unwrap(),
            None => req.body(Body::empty()).unwrap(),
        };
        self.send(req).await
    }

    pub async fn send(&self, req: Request<Body>) -> (StatusCode, HeaderMap, Value) {
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, headers, json)
    }

    pub async fn raw(&self, req: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, headers, bytes.to_vec())
    }

    /// Logs in (mobile client) and returns the JSON body.
    pub async fn login(&self, email: &str, pw: &str) -> Value {
        let (status, _, body) = self
            .request(
                Method::POST,
                "/v1/auth/login",
                Some(serde_json::json!({ "email": email, "password": pw })),
                &[],
            )
            .await;
        assert_eq!(status, StatusCode::OK, "login failed: {body}");
        body
    }

    pub async fn token(&self, email: &str, pw: &str) -> String {
        self.login(email, pw).await["access_token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    pub async fn create_org(&self, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO organizations (id, name, slug) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(name)
            .bind(format!(
                "{}-{}",
                name.to_lowercase().replace(' ', "-"),
                &id.simple().to_string()[24..]
            ))
            .execute(&self.owner)
            .await
            .unwrap();
        id
    }

    /// Inserts a user as owner. `membership` = (org, "org_admin" | "talent").
    pub async fn create_user(
        &self,
        email: &str,
        pw: &str,
        membership: Option<(Uuid, &str)>,
        platform_admin: bool,
    ) -> Uuid {
        let id = Uuid::now_v7();
        let hash = password::hash(pw.into()).await.unwrap();
        sqlx::query("INSERT INTO users (id, email, name, password_hash, is_platform_admin) VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(email)
            .bind(email.split('@').next().unwrap())
            .bind(hash)
            .bind(platform_admin)
            .execute(&self.owner)
            .await
            .unwrap();
        if let Some((org, role)) = membership {
            sqlx::query(
                "INSERT INTO org_memberships (organization_id, user_id, role) VALUES ($1, $2, $3::org_role)",
            )
            .bind(org)
            .bind(id)
            .bind(role)
            .execute(&self.owner)
            .await
            .unwrap();
        }
        id
    }
}

pub const PW: &str = "rahasia-123";

impl TestCtx {
    /// Creates an organization with an org admin; returns (org id, bearer header).
    pub async fn org_admin(&self, org_name: &str) -> (Uuid, String) {
        let org = self.create_org(org_name).await;
        let email = format!("admin@{}.test", org_name.to_lowercase().replace(' ', "-"));
        self.create_user(&email, PW, Some((org, "org_admin")), false)
            .await;
        (org, bearer(&self.token(&email, PW).await))
    }

    /// Creates a talent in `org`; returns the bearer header.
    pub async fn talent(&self, org: Uuid, email: &str) -> String {
        self.create_user(email, PW, Some((org, "talent")), false).await;
        bearer(&self.token(email, PW).await)
    }

    /// Creates a platform admin; returns (user id, bearer header).
    pub async fn platform_admin(&self) -> (Uuid, String) {
        let id = self.create_user("root@platform.test", PW, None, true).await;
        (id, bearer(&self.token("root@platform.test", PW).await))
    }

    /// Authenticated JSON request; returns status and body.
    pub async fn call(
        &self,
        method: Method,
        uri: &str,
        auth: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, _, json) = self.request(method, uri, body, &[("authorization", auth)]).await;
        (status, json)
    }
}

pub fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

// ---------------------------------------------------------------------------------------------
// Pronunciation practice helpers (M3).

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use talentatalk_api::scoring::{PhonemeScore, PhonemeStatus, ScoreError, ScoreInput, ScoreResult, Scorer};

const BOUNDARY: &str = "----talentatalk-practice-boundary";

/// Scorer double: returns `outcome` (after `delay`) and counts calls.
pub struct FakeScorer {
    pub calls: AtomicUsize,
    pub outcome: std::sync::Mutex<Result<ScoreResult, ScoreError>>,
    pub delay: Duration,
    pub last: std::sync::Mutex<Option<ScoreInput>>,
}

impl FakeScorer {
    pub fn ok() -> Arc<Self> {
        Self::with(Ok(perfect_result()), Duration::ZERO)
    }

    pub fn with(outcome: Result<ScoreResult, ScoreError>, delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            outcome: std::sync::Mutex::new(outcome),
            delay,
            last: std::sync::Mutex::new(None),
        })
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn set(&self, outcome: Result<ScoreResult, ScoreError>) {
        *self.outcome.lock().unwrap() = outcome;
    }
}

impl Scorer for FakeScorer {
    fn score(&self, input: ScoreInput) -> futures::future::BoxFuture<'_, Result<ScoreResult, ScoreError>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            *self.last.lock().unwrap() = Some(input);
            if !self.delay.is_zero() {
                tokio::time::sleep(self.delay).await;
            }
            self.outcome.lock().unwrap().clone()
        })
    }
}

/// "θ ɪ ŋ k" with one substitution.
pub fn perfect_result() -> ScoreResult {
    let p = |e: &str, s: &str, status| PhonemeScore {
        expected: e.into(),
        spoken: s.into(),
        status,
    };
    ScoreResult {
        score: 75.0,
        spoken_ipa: "s ɪ ŋ k".into(),
        target_ipa: "θ ɪ ŋ k".into(),
        phonemes: vec![
            p("θ", "s", PhonemeStatus::Substituted),
            p("ɪ", "ɪ", PhonemeStatus::Correct),
            p("ŋ", "ŋ", PhonemeStatus::Correct),
            p("k", "k", PhonemeStatus::Correct),
        ],
        model_version: "fake-1".into(),
    }
}

/// A valid 1-second WAV.
pub fn wav() -> Vec<u8> {
    talentatalk_api::audio::tone_wav(1000, 16_000)
}

fn practice_multipart(item_id: Option<&str>, audio: Option<&[u8]>) -> Vec<u8> {
    let mut body = Vec::new();
    if let Some(id) = item_id {
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"item_id\"\r\n\r\n{id}\r\n")
                .as_bytes(),
        );
    }
    if let Some(audio) = audio {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"rec.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(audio);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

impl TestCtx {
    /// Rebuilds the router over the same database with another scorer.
    pub fn with_scorer(mut self, scorer: Arc<dyn Scorer>) -> Self {
        self.state = self.state.clone().with_scorer(scorer);
        let config = self.state.config.clone();
        self.router = router(self.state.clone(), &config)
            .layer(MockConnectInfo(std::net::SocketAddr::from(([10, 0, 0, 1], 4000))));
        self
    }

    /// Same context with a changed configuration (router rebuilt).
    pub fn with_config(mut self, change: impl FnOnce(&mut Config)) -> Self {
        let mut config = (*self.state.config).clone();
        change(&mut config);
        self.state.config = Arc::new(config.clone());
        self.router = router(self.state.clone(), &config)
            .layer(MockConnectInfo(std::net::SocketAddr::from(([10, 0, 0, 1], 4000))));
        self
    }

    /// Creates a pronunciation item (`auth` = an admin) and returns its id.
    pub async fn practice_item(&self, auth: &str, text: &str, ipa: &str) -> String {
        let (status, body) = self
            .call(
                Method::POST,
                "/v1/pronunciation-items",
                auth,
                Some(serde_json::json!({"kind": "word", "category": "θ", "text": text, "ipa": ipa})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["id"].as_str().unwrap().to_owned()
    }

    /// `POST /v1/pronunciation/attempts` with optional fields.
    pub async fn submit_attempt(
        &self,
        auth: &str,
        item_id: Option<&str>,
        audio: Option<&[u8]>,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(Method::POST)
            .uri("/v1/pronunciation/attempts")
            .header("authorization", auth)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(practice_multipart(item_id, audio)))
            .unwrap();
        let (status, _, body) = self.send(req).await;
        (status, body)
    }

    pub async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
            .fetch_one(&self.owner)
            .await
            .unwrap()
    }
}

// ---------------------------------------------------------------------------------------------
// Exam and placement helpers (M4).

impl TestCtx {
    /// Creates an exam set with these (sentence, ipa) items as `auth` (an admin); returns its id.
    pub async fn exam_set(&self, auth: &str, category: &str, title: &str, items: &[(&str, &str)]) -> String {
        let (status, body) = self
            .call(
                Method::POST,
                "/v1/exam-sets",
                auth,
                Some(serde_json::json!({"category": category, "title": title})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let id = body["id"].as_str().unwrap().to_owned();
        for (sentence, ipa) in items {
            let (status, body) = self
                .call(
                    Method::POST,
                    &format!("/v1/exam-sets/{id}/items"),
                    auth,
                    Some(serde_json::json!({"sentence": sentence, "ipa": ipa})),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
        }
        id
    }

    /// `POST /v1/exam-sessions/{session}/answers/{position}` with an optional audio part.
    pub async fn answer(
        &self,
        auth: &str,
        session: &str,
        position: i32,
        audio: Option<&[u8]>,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(Method::POST)
            .uri(format!("/v1/exam-sessions/{session}/answers/{position}"))
            .header("authorization", auth)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(practice_multipart(None, audio)))
            .unwrap();
        let (status, _, body) = self.send(req).await;
        (status, body)
    }

    /// Runs the job runner until the queue is empty (due jobs only).
    pub async fn drain_jobs(&self) -> usize {
        let mut total = 0;
        loop {
            let n = talentatalk_api::jobs::run_once(&self.state, 10).await.unwrap();
            if n == 0 {
                return total;
            }
            total += n;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Conversation helpers (M5).

use talentatalk_api::conversation::ai::{
    ConversationAi, GrammarIssue, ReplyEvent, ReplyInput, ReplyStream, SummaryInput, SummaryOutput,
    TranscribeInput, Transcript, TurnFeedback,
};

/// Conversation AI double: deterministic replies, configurable failures, records calls.
pub struct FakeConversationAi {
    pub transcript: std::sync::Mutex<Result<Transcript, ScoreError>>,
    /// Error returned instead of a reply (after one delta when `break_mid_stream`).
    pub reply_error: std::sync::Mutex<Option<ScoreError>>,
    pub break_mid_stream: std::sync::atomic::AtomicBool,
    pub summary: std::sync::Mutex<Result<SummaryOutput, ScoreError>>,
    pub replies: std::sync::Mutex<Vec<ReplyInput>>,
    pub transcribe_calls: AtomicUsize,
    pub summarize_calls: AtomicUsize,
}

impl FakeConversationAi {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            transcript: std::sync::Mutex::new(Ok(Transcript {
                text: "I worked on payments.".into(),
                speech_seconds: 2.0,
                words_per_minute: 120.0,
                model_version: "fake-stt".into(),
            })),
            reply_error: std::sync::Mutex::new(None),
            break_mid_stream: std::sync::atomic::AtomicBool::new(false),
            summary: std::sync::Mutex::new(Ok(SummaryOutput {
                comment: "Bagus".into(),
                strengths: vec!["Lancar".into()],
                improvements: vec!["Contoh konkret".into()],
                model_version: "fake-llm".into(),
            })),
            replies: std::sync::Mutex::new(Vec::new()),
            transcribe_calls: AtomicUsize::new(0),
            summarize_calls: AtomicUsize::new(0),
        })
    }

    pub fn reply_calls(&self) -> usize {
        self.replies.lock().unwrap().len()
    }

    /// The reply text the fake produces for `input`.
    pub fn reply_text(input: &ReplyInput) -> String {
        match (&input.next_question, input.kind) {
            (Some(q), _) => format!("Good answer. Next question: {q}"),
            (None, talentatalk_api::conversation::ConversationKind::Interview) => {
                "Thank you, that was the last question.".into()
            }
            (None, _) => "Nice. Tell me more.".into(),
        }
    }
}

impl ConversationAi for FakeConversationAi {
    fn transcribe(
        &self,
        _input: TranscribeInput,
    ) -> futures::future::BoxFuture<'_, Result<Transcript, ScoreError>> {
        Box::pin(async move {
            self.transcribe_calls.fetch_add(1, Ordering::SeqCst);
            self.transcript.lock().unwrap().clone()
        })
    }

    fn reply(&self, input: ReplyInput) -> futures::future::BoxFuture<'_, Result<ReplyStream, ScoreError>> {
        Box::pin(async move {
            self.replies.lock().unwrap().push(input.clone());
            let error = self.reply_error.lock().unwrap().clone();
            let mid = self.break_mid_stream.load(Ordering::SeqCst);
            let text = Self::reply_text(&input);
            let mut events: Vec<Result<ReplyEvent, ScoreError>> = Vec::new();
            match error {
                Some(err) if !mid => return Err(err),
                Some(err) => {
                    events.push(Ok(ReplyEvent::Delta("Partial ".into())));
                    events.push(Err(err));
                }
                None => {
                    for word in text.split_inclusive(' ') {
                        events.push(Ok(ReplyEvent::Delta(word.to_owned())));
                    }
                    let lower = input.user_text.chars().next().is_some_and(char::is_lowercase);
                    events.push(Ok(ReplyEvent::Feedback(TurnFeedback {
                        grammar_issues: if lower {
                            vec![GrammarIssue {
                                excerpt: input.user_text.split(' ').next().unwrap_or_default().into(),
                                message: "Awali kalimat dengan huruf kapital".into(),
                                suggestion: "Kapital".into(),
                            }]
                        } else {
                            vec![]
                        },
                        comment: "Ok".into(),
                        model_version: "fake-llm".into(),
                    })));
                }
            }
            Ok(futures::StreamExt::boxed(futures::stream::iter(events)))
        })
    }

    fn summarize(
        &self,
        _input: SummaryInput,
    ) -> futures::future::BoxFuture<'_, Result<SummaryOutput, ScoreError>> {
        Box::pin(async move {
            self.summarize_calls.fetch_add(1, Ordering::SeqCst);
            self.summary.lock().unwrap().clone()
        })
    }
}

fn turn_multipart(text: Option<&str>, audio: Option<&[u8]>) -> Vec<u8> {
    let mut body = Vec::new();
    if let Some(text) = text {
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"text\"\r\n\r\n{text}\r\n")
                .as_bytes(),
        );
    }
    if let Some(audio) = audio {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"turn.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(audio);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

impl TestCtx {
    /// Rebuilds the router over the same database with another conversation AI.
    pub fn with_conversation_ai(mut self, ai: Arc<dyn ConversationAi>) -> Self {
        self.state = self.state.clone().with_conversation_ai(ai);
        let config = self.state.config.clone();
        self.router = router(self.state.clone(), &config)
            .layer(MockConnectInfo(std::net::SocketAddr::from(([10, 0, 0, 1], 4000))));
        self
    }

    /// Creates a conversation topic as `auth` (an admin); returns its id.
    pub async fn topic(&self, auth: &str, title: &str, level: &str) -> String {
        let (status, body) = self
            .call(
                Method::POST,
                "/v1/conversation-topics",
                auth,
                Some(serde_json::json!({"title": title, "description": "Talk about it", "level": level})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["id"].as_str().unwrap().to_owned()
    }

    /// Creates an interview question as `auth` (an admin).
    pub async fn question(&self, auth: &str, question: &str) {
        let (status, body) = self
            .call(
                Method::POST,
                "/v1/interview-questions",
                auth,
                Some(serde_json::json!({"question": question, "position_tag": "Backend"})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    /// `POST /v1/conversations/{id}/turns` with optional `text` / `audio` parts.
    pub async fn send_turn(
        &self,
        auth: &str,
        session: &str,
        text: Option<&str>,
        audio: Option<&[u8]>,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(Method::POST)
            .uri(format!("/v1/conversations/{session}/turns"))
            .header("authorization", auth)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(turn_multipart(text, audio)))
            .unwrap();
        let (status, _, body) = self.send(req).await;
        (status, body)
    }
}
