//! `GrpcConversationAi` against in-process fake `ai.v1.Speech` / `ai.v1.Conversation` servers.

use std::{net::SocketAddr, pin::Pin, sync::Mutex, time::Duration};

use futures::{Stream, StreamExt};
use talentatalk_api::{
    ai::v1::{
        self as pb,
        conversation_server::{Conversation, ConversationServer},
        speech_server::{Speech, SpeechServer},
    },
    conversation::{
        ConversationKind,
        ai::{
            ConversationAi, GrammarIssue, GrpcConversationAi, HistoryTurn, ReplyEvent, ReplyInput, Speaker,
            SummaryInput, TranscribeInput, collect_reply,
        },
    },
    scoring::ScoreError,
};
use tonic::{
    Code, Request, Response, Status,
    transport::{Endpoint, Server, server::TcpIncoming},
};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Ok,
    Fail(Code),
    /// Reply stream ends without the feedback chunk.
    Truncated,
}

struct Fake {
    mode: Mode,
    seen_reply: Mutex<Option<pb::ReplyRequest>>,
}

type ChunkStream = Pin<Box<dyn Stream<Item = Result<pb::ReplyChunk, Status>> + Send>>;

#[tonic::async_trait]
impl Speech for Fake {
    async fn transcribe(
        &self,
        request: Request<pb::TranscribeRequest>,
    ) -> Result<Response<pb::TranscribeResponse>, Status> {
        if let Mode::Fail(code) = self.mode {
            return Err(Status::new(code, "fake failure"));
        }
        assert_eq!(request.into_inner().audio.unwrap().mime_type, "audio/wav");
        Ok(Response::new(pb::TranscribeResponse {
            text: "  Hello there. ".into(),
            speech_seconds: 1.5,
            words_per_minute: 80.04,
            model_version: "fake-stt".into(),
        }))
    }
}

#[tonic::async_trait]
impl Conversation for Fake {
    type ReplyStream = ChunkStream;

    async fn reply(&self, request: Request<pb::ReplyRequest>) -> Result<Response<ChunkStream>, Status> {
        *self.seen_reply.lock().unwrap() = Some(request.into_inner());
        if let Mode::Fail(code) = self.mode {
            return Err(Status::new(code, "fake failure"));
        }
        let delta = |d: &str| {
            Ok(pb::ReplyChunk {
                payload: Some(pb::reply_chunk::Payload::Delta(d.into())),
            })
        };
        let mut chunks = vec![delta("Nice "), delta("answer.")];
        if self.mode == Mode::Ok {
            chunks.push(Ok(pb::ReplyChunk {
                payload: Some(pb::reply_chunk::Payload::Feedback(pb::Feedback {
                    grammar_issues: vec![pb::GrammarIssue {
                        excerpt: "i".into(),
                        message: "Kapital".into(),
                        suggestion: "I".into(),
                    }],
                    comment: "Ok".into(),
                    model_version: "fake-llm".into(),
                })),
            }));
        }
        Ok(Response::new(futures::stream::iter(chunks).boxed()))
    }

    async fn summarize(
        &self,
        request: Request<pb::SummarizeRequest>,
    ) -> Result<Response<pb::SummarizeResponse>, Status> {
        if let Mode::Fail(code) = self.mode {
            return Err(Status::new(code, "fake failure"));
        }
        let r = request.into_inner();
        Ok(Response::new(pb::SummarizeResponse {
            comment: format!("{} turns at {} wpm", r.history.len(), r.avg_wpm),
            strengths: vec!["Lancar".into()],
            improvements: vec![],
            model_version: "fake-llm".into(),
        }))
    }
}

async fn serve(mode: Mode) -> (GrpcConversationAi, std::sync::Arc<Fake>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let fake = std::sync::Arc::new(Fake {
        mode,
        seen_reply: Mutex::new(None),
    });
    let (speech, conversation) = (
        SpeechServer::from_arc(fake.clone()),
        ConversationServer::from_arc(fake.clone()),
    );
    tokio::spawn(async move {
        Server::builder()
            .add_service(speech)
            .add_service(conversation)
            .serve_with_incoming(TcpIncoming::from(listener))
            .await
            .unwrap();
    });
    let channel = Endpoint::from_shared(format!("http://{addr}"))
        .unwrap()
        .connect_timeout(Duration::from_millis(500))
        .connect_lazy();
    (GrpcConversationAi::new(channel), fake)
}

fn reply_input() -> ReplyInput {
    ReplyInput {
        kind: ConversationKind::Interview,
        context: "Backend".into(),
        level: Some("intermediate".into()),
        history: vec![HistoryTurn {
            speaker: Speaker::Assistant,
            text: "Tell me about yourself.".into(),
        }],
        user_text: "i build APIs".into(),
        next_question: Some("Why us?".into()),
    }
}

#[tokio::test]
async fn transcribe_maps_fields() {
    let (ai, _) = serve(Mode::Ok).await;
    let t = ai
        .transcribe(TranscribeInput {
            audio: vec![1, 2],
            mime_type: "audio/wav".into(),
        })
        .await
        .unwrap();
    assert_eq!(t.text, "Hello there.");
    assert_eq!(t.words_per_minute, 80.0);
    assert_eq!(t.speech_seconds, 1.5);
    assert_eq!(t.model_version, "fake-stt");
}

#[tokio::test]
async fn reply_streams_deltas_then_feedback() {
    let (ai, fake) = serve(Mode::Ok).await;
    let stream = ai.reply(reply_input()).await.unwrap();
    let events: Vec<ReplyEvent> = stream.map(Result::unwrap).collect().await;
    assert_eq!(events[0], ReplyEvent::Delta("Nice ".into()));
    let ReplyEvent::Feedback(f) = events.last().unwrap() else {
        panic!("feedback last")
    };
    assert_eq!(
        f.grammar_issues,
        vec![GrammarIssue {
            excerpt: "i".into(),
            message: "Kapital".into(),
            suggestion: "I".into()
        }]
    );
    let seen = fake.seen_reply.lock().unwrap().clone().unwrap();
    assert_eq!(seen.kind, pb::SessionKind::Interview as i32);
    assert_eq!(seen.next_question, "Why us?");
    assert_eq!(seen.level, "intermediate");
    assert_eq!(seen.history[0].role, pb::Role::Assistant as i32);

    let (text, feedback) = collect_reply(ai.reply(reply_input()).await.unwrap())
        .await
        .unwrap();
    assert_eq!(text, "Nice answer.");
    assert_eq!(feedback.comment, "Ok");
}

#[tokio::test]
async fn truncated_reply_is_transient() {
    let (ai, _) = serve(Mode::Truncated).await;
    let err = collect_reply(ai.reply(reply_input()).await.unwrap())
        .await
        .unwrap_err();
    assert!(matches!(err, ScoreError::Transient(_)), "{err:?}");
}

#[tokio::test]
async fn summarize_maps_fields() {
    let (ai, _) = serve(Mode::Ok).await;
    let s = ai
        .summarize(SummaryInput {
            kind: ConversationKind::Conversation,
            context: "Remote work".into(),
            history: reply_input().history,
            avg_wpm: 120.0,
        })
        .await
        .unwrap();
    assert_eq!(s.comment, "1 turns at 120 wpm");
    assert_eq!(s.strengths, vec!["Lancar".to_owned()]);
}

#[tokio::test]
async fn status_codes_map_to_errors() {
    for (code, expected) in [
        (Code::InvalidArgument, "rejected"),
        (Code::Unavailable, "unavailable"),
        (Code::Internal, "transient"),
    ] {
        let (ai, _) = serve(Mode::Fail(code)).await;
        let kind = |e: ScoreError| match e {
            ScoreError::Rejected(_) => "rejected",
            ScoreError::Unavailable(_) => "unavailable",
            ScoreError::Transient(_) => "transient",
        };
        let t = ai
            .transcribe(TranscribeInput {
                audio: vec![],
                mime_type: "audio/wav".into(),
            })
            .await
            .unwrap_err();
        assert_eq!(kind(t), expected, "transcribe {code:?}");
        let r = match ai.reply(reply_input()).await {
            Err(e) => e,
            Ok(stream) => collect_reply(stream).await.unwrap_err(),
        };
        assert_eq!(kind(r), expected, "reply {code:?}");
    }
}
