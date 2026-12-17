//! The seam between the conversation jobs and the AI service: transcription
//! (`ai.v1.Speech/Transcribe`), streamed replies (`ai.v1.Conversation/Reply`) and session
//! summaries (`ai.v1.Conversation/Summarize`). Production uses [`GrpcConversationAi`]; tests
//! substitute their own [`ConversationAi`].

use std::time::Duration;

use futures::{StreamExt, future::BoxFuture, stream::BoxStream};
use serde::{Deserialize, Serialize};
use tonic::transport::Channel;
use utoipa::ToSchema;

use super::ConversationKind;
use crate::{
    ai::v1::{self as pb, conversation_client::ConversationClient, speech_client::SpeechClient},
    scoring::{AiError, map_status},
};

#[derive(Debug, Clone)]
pub struct TranscribeInput {
    pub audio: Vec<u8>,
    pub mime_type: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transcript {
    pub text: String,
    pub speech_seconds: f32,
    pub words_per_minute: f32,
    pub model_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryTurn {
    pub speaker: Speaker,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ReplyInput {
    pub kind: ConversationKind,
    /// Topic (conversation) or interview context.
    pub context: String,
    pub level: Option<String>,
    /// Earlier turns, oldest first (without the current user text).
    pub history: Vec<HistoryTurn>,
    pub user_text: String,
    /// Interview only: the question to ask next (`None` = close the interview).
    pub next_question: Option<String>,
}

/// One grammar problem in a user turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct GrammarIssue {
    pub excerpt: String,
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnFeedback {
    pub grammar_issues: Vec<GrammarIssue>,
    pub comment: String,
    pub model_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyEvent {
    Delta(String),
    /// Always the last event of a successful reply.
    Feedback(TurnFeedback),
}

pub type ReplyStream = BoxStream<'static, Result<ReplyEvent, AiError>>;

#[derive(Debug, Clone)]
pub struct SummaryInput {
    pub kind: ConversationKind,
    pub context: String,
    pub history: Vec<HistoryTurn>,
    pub avg_wpm: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryOutput {
    pub comment: String,
    pub strengths: Vec<String>,
    pub improvements: Vec<String>,
    pub model_version: String,
}

pub trait ConversationAi: Send + Sync {
    fn transcribe(&self, input: TranscribeInput) -> BoxFuture<'_, Result<Transcript, AiError>>;
    /// Opens the reply stream; errors may also arrive inside the stream.
    fn reply(&self, input: ReplyInput) -> BoxFuture<'_, Result<ReplyStream, AiError>>;
    fn summarize(&self, input: SummaryInput) -> BoxFuture<'_, Result<SummaryOutput, AiError>>;
}

/// gRPC client over the shared lazily connected channel.
pub struct GrpcConversationAi {
    channel: Channel,
    pub transcribe_timeout: Duration,
    pub reply_timeout: Duration,
    pub summarize_timeout: Duration,
}

impl GrpcConversationAi {
    pub fn new(channel: Channel) -> Self {
        Self {
            channel,
            transcribe_timeout: Duration::from_secs(30),
            reply_timeout: Duration::from_secs(60),
            summarize_timeout: Duration::from_secs(30),
        }
    }
}

fn kind(kind: ConversationKind) -> i32 {
    match kind {
        ConversationKind::Conversation => pb::SessionKind::Conversation as i32,
        ConversationKind::Interview => pb::SessionKind::Interview as i32,
    }
}

fn history(turns: Vec<HistoryTurn>) -> Vec<pb::Turn> {
    turns
        .into_iter()
        .map(|t| pb::Turn {
            role: match t.speaker {
                Speaker::User => pb::Role::User as i32,
                Speaker::Assistant => pb::Role::Assistant as i32,
            },
            text: t.text,
        })
        .collect()
}

fn feedback(f: pb::Feedback) -> TurnFeedback {
    TurnFeedback {
        grammar_issues: f
            .grammar_issues
            .into_iter()
            .map(|i| GrammarIssue {
                excerpt: i.excerpt,
                message: i.message,
                suggestion: i.suggestion,
            })
            .collect(),
        comment: f.comment,
        model_version: f.model_version,
    }
}

impl ConversationAi for GrpcConversationAi {
    fn transcribe(&self, input: TranscribeInput) -> BoxFuture<'_, Result<Transcript, AiError>> {
        Box::pin(async move {
            let mut client = SpeechClient::new(self.channel.clone());
            let mut request = tonic::Request::new(pb::TranscribeRequest {
                audio: Some(pb::Audio {
                    data: input.audio,
                    mime_type: input.mime_type,
                }),
                language: "en-US".into(),
            });
            request.set_timeout(self.transcribe_timeout);
            let r = client.transcribe(request).await.map_err(map_status)?.into_inner();
            if !r.words_per_minute.is_finite() || r.words_per_minute < 0.0 || r.speech_seconds < 0.0 {
                return Err(AiError::Transient("invalid transcript metrics".into()));
            }
            Ok(Transcript {
                text: r.text.trim().to_owned(),
                speech_seconds: r.speech_seconds,
                words_per_minute: (r.words_per_minute * 10.0).round() / 10.0,
                model_version: r.model_version,
            })
        })
    }

    fn reply(&self, input: ReplyInput) -> BoxFuture<'_, Result<ReplyStream, AiError>> {
        Box::pin(async move {
            let mut client = ConversationClient::new(self.channel.clone());
            let mut request = tonic::Request::new(pb::ReplyRequest {
                kind: kind(input.kind),
                context: input.context,
                history: history(input.history),
                user_text: input.user_text,
                next_question: input.next_question.unwrap_or_default(),
                level: input.level.unwrap_or_default(),
            });
            request.set_timeout(self.reply_timeout);
            let stream = client.reply(request).await.map_err(map_status)?.into_inner();
            let events = stream.map(|chunk| match chunk {
                Ok(pb::ReplyChunk {
                    payload: Some(pb::reply_chunk::Payload::Delta(d)),
                }) => Ok(ReplyEvent::Delta(d)),
                Ok(pb::ReplyChunk {
                    payload: Some(pb::reply_chunk::Payload::Feedback(f)),
                }) => Ok(ReplyEvent::Feedback(feedback(f))),
                Ok(pb::ReplyChunk { payload: None }) => Err(AiError::Transient("empty reply chunk".into())),
                Err(status) => Err(map_status(status)),
            });
            Ok(events.boxed())
        })
    }

    fn summarize(&self, input: SummaryInput) -> BoxFuture<'_, Result<SummaryOutput, AiError>> {
        Box::pin(async move {
            let mut client = ConversationClient::new(self.channel.clone());
            let mut request = tonic::Request::new(pb::SummarizeRequest {
                kind: kind(input.kind),
                context: input.context,
                history: history(input.history),
                avg_wpm: input.avg_wpm,
            });
            request.set_timeout(self.summarize_timeout);
            let r = client.summarize(request).await.map_err(map_status)?.into_inner();
            Ok(SummaryOutput {
                comment: r.comment,
                strengths: r.strengths,
                improvements: r.improvements,
                model_version: r.model_version,
            })
        })
    }
}

/// Drains a reply stream into (full text, feedback). A stream that ends without feedback is a
/// transient error (the AI service died mid-reply).
pub async fn collect_reply(mut stream: ReplyStream) -> Result<(String, TurnFeedback), AiError> {
    let mut text = String::new();
    while let Some(event) = stream.next().await {
        match event? {
            ReplyEvent::Delta(d) => text.push_str(&d),
            ReplyEvent::Feedback(f) => return Ok((text, f)),
        }
    }
    Err(AiError::Transient("reply stream ended without feedback".into()))
}
