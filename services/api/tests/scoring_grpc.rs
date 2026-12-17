//! `GrpcScorer` against an in-process fake `ai.v1.Pronunciation` server (no database needed).

use std::{net::SocketAddr, sync::Mutex, time::Duration};

use talentatalk_api::{
    ai::v1::{
        self as pb,
        pronunciation_server::{Pronunciation, PronunciationServer},
    },
    scoring::{GrpcScorer, PhonemeScore, PhonemeStatus, ScoreError, ScoreInput, Scorer},
};
use tonic::{
    Code, Request, Response, Status,
    transport::{Endpoint, Server, server::TcpIncoming},
};

/// Answers with `reply` and records the last request.
struct Fake {
    reply: Result<pb::ScoreResponse, Code>,
    seen: Mutex<Option<pb::ScoreRequest>>,
}

#[tonic::async_trait]
impl Pronunciation for Fake {
    async fn score(&self, request: Request<pb::ScoreRequest>) -> Result<Response<pb::ScoreResponse>, Status> {
        *self.seen.lock().unwrap() = Some(request.into_inner());
        match &self.reply {
            Ok(r) => Ok(Response::new(r.clone())),
            Err(code) => Err(Status::new(*code, "fake failure")),
        }
    }
}

async fn serve(reply: Result<pb::ScoreResponse, Code>) -> (SocketAddr, std::sync::Arc<Fake>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let fake = std::sync::Arc::new(Fake {
        reply,
        seen: Mutex::new(None),
    });
    let service = PronunciationServer::from_arc(fake.clone());
    tokio::spawn(async move {
        Server::builder()
            .add_service(service)
            .serve_with_incoming(TcpIncoming::from(listener))
            .await
            .unwrap();
    });
    (addr, fake)
}

fn scorer(addr: SocketAddr) -> GrpcScorer {
    let channel = Endpoint::from_shared(format!("http://{addr}"))
        .unwrap()
        .connect_timeout(Duration::from_millis(500))
        .connect_lazy();
    GrpcScorer::new(channel, Duration::from_secs(5))
}

fn input() -> ScoreInput {
    ScoreInput {
        audio: vec![1, 2, 3],
        mime_type: "audio/wav".into(),
        target_text: "think".into(),
        target_ipa: "θɪŋk".into(),
    }
}

fn phoneme(expected: &str, spoken: &str, status: pb::PhonemeStatus) -> pb::PhonemeResult {
    pb::PhonemeResult {
        expected: expected.into(),
        spoken: spoken.into(),
        status: status as i32,
    }
}

#[tokio::test]
async fn grpc_scorer_maps_response() {
    let (addr, fake) = serve(Ok(pb::ScoreResponse {
        score: 66.666,
        spoken_ipa: "s ɪ ŋ k ə".into(),
        target_ipa: "θ ɪ ŋ k".into(),
        phonemes: vec![
            phoneme("θ", "s", pb::PhonemeStatus::Substituted),
            phoneme("ɪ", "ɪ", pb::PhonemeStatus::Correct),
            phoneme("ŋ", "", pb::PhonemeStatus::Missing),
            phoneme("", "ə", pb::PhonemeStatus::Extra),
        ],
        model_version: "fake-1".into(),
    }))
    .await;
    let result = scorer(addr).score(input()).await.unwrap();
    assert_eq!(result.score, 66.7);
    assert_eq!(result.model_version, "fake-1");
    assert_eq!(
        result.phonemes,
        vec![
            PhonemeScore {
                expected: "θ".into(),
                spoken: "s".into(),
                status: PhonemeStatus::Substituted
            },
            PhonemeScore {
                expected: "ɪ".into(),
                spoken: "ɪ".into(),
                status: PhonemeStatus::Correct
            },
            PhonemeScore {
                expected: "ŋ".into(),
                spoken: String::new(),
                status: PhonemeStatus::Missing
            },
            PhonemeScore {
                expected: String::new(),
                spoken: "ə".into(),
                status: PhonemeStatus::Extra
            },
        ]
    );
    let seen = fake.seen.lock().unwrap().clone().unwrap();
    assert_eq!(seen.target_ipa, "θɪŋk");
    assert_eq!(seen.language, "en-US");
    assert_eq!(seen.audio.unwrap().mime_type, "audio/wav");
}

#[tokio::test]
async fn grpc_status_codes_map_to_errors() {
    for (code, expected) in [
        (Code::InvalidArgument, "rejected"),
        (Code::FailedPrecondition, "rejected"),
        (Code::Unavailable, "unavailable"),
        (Code::Internal, "transient"),
        (Code::DeadlineExceeded, "transient"),
        (Code::Unimplemented, "transient"),
    ] {
        let (addr, _) = serve(Err(code)).await;
        let err = scorer(addr).score(input()).await.unwrap_err();
        let kind = match err {
            ScoreError::Rejected(_) => "rejected",
            ScoreError::Unavailable(_) => "unavailable",
            ScoreError::Transient(_) => "transient",
        };
        assert_eq!(kind, expected, "{code:?}");
    }
}

#[tokio::test]
async fn invalid_phoneme_status_is_transient() {
    let (addr, _) = serve(Ok(pb::ScoreResponse {
        score: 50.0,
        phonemes: vec![phoneme("θ", "θ", pb::PhonemeStatus::Unspecified)],
        ..Default::default()
    }))
    .await;
    let err = scorer(addr).score(input()).await.unwrap_err();
    assert!(matches!(err, ScoreError::Transient(_)), "{err:?}");
}

#[tokio::test]
async fn unreachable_ai_is_unavailable() {
    // Bind and drop a listener to get a port nobody listens on.
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let err = scorer(addr).score(input()).await.unwrap_err();
    assert!(matches!(err, ScoreError::Unavailable(_)), "{err:?}");
}
