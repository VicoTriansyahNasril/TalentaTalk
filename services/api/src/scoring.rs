//! The seam between the job runner and the AI service. Production uses [`GrpcScorer`]
//! (`ai.v1.Pronunciation/Score`); tests substitute their own [`Scorer`].

use std::time::Duration;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tonic::{Code, transport::Channel};
use utoipa::ToSchema;

use crate::ai::v1::{self as pb, pronunciation_client::PronunciationClient};

#[derive(Debug, Clone)]
pub struct ScoreInput {
    pub audio: Vec<u8>,
    pub mime_type: String,
    pub target_text: String,
    pub target_ipa: String,
}

/// How one target phoneme was pronounced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhonemeStatus {
    Correct,
    Substituted,
    Missing,
    Extra,
}

/// Per-phoneme feedback. `expected` is empty for an extra phoneme, `spoken` for a missing one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PhonemeScore {
    pub expected: String,
    pub spoken: String,
    pub status: PhonemeStatus,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScoreResult {
    pub score: f32,
    pub spoken_ipa: String,
    pub target_ipa: String,
    pub phonemes: Vec<PhonemeScore>,
    pub model_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScoreError {
    /// The AI service cannot be reached; the job waits without consuming a retry.
    #[error("AI service unavailable: {0}")]
    Unavailable(String),
    /// The AI service refused the input (bad audio); retrying cannot help.
    #[error("AI service rejected the input: {0}")]
    Rejected(String),
    /// Anything else (timeouts, internal errors, malformed responses); retried with backoff.
    #[error("scoring failed: {0}")]
    Transient(String),
}

/// Errors of every AI call (scoring, transcription, replies, summaries) share this shape.
pub type AiError = ScoreError;

pub trait Scorer: Send + Sync {
    fn score(&self, input: ScoreInput) -> BoxFuture<'_, Result<ScoreResult, ScoreError>>;
}

/// gRPC client over a lazily connected channel (no connection is opened until the first call).
pub struct GrpcScorer {
    channel: Channel,
    timeout: Duration,
}

impl GrpcScorer {
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);

    pub fn new(channel: Channel, timeout: Duration) -> Self {
        Self { channel, timeout }
    }
}

impl Scorer for GrpcScorer {
    fn score(&self, input: ScoreInput) -> BoxFuture<'_, Result<ScoreResult, ScoreError>> {
        Box::pin(async move {
            let mut client = PronunciationClient::new(self.channel.clone());
            let mut request = tonic::Request::new(pb::ScoreRequest {
                audio: Some(pb::Audio {
                    data: input.audio,
                    mime_type: input.mime_type,
                }),
                target_text: input.target_text,
                target_ipa: input.target_ipa,
                language: "en-US".into(),
            });
            request.set_timeout(self.timeout);
            let response = client.score(request).await.map_err(map_status)?;
            from_response(response.into_inner())
        })
    }
}

pub(crate) fn map_status(status: tonic::Status) -> ScoreError {
    let message = format!("{:?}: {}", status.code(), status.message());
    match status.code() {
        Code::Unavailable => ScoreError::Unavailable(message),
        Code::InvalidArgument | Code::FailedPrecondition => ScoreError::Rejected(message),
        _ => ScoreError::Transient(message),
    }
}

fn from_response(r: pb::ScoreResponse) -> Result<ScoreResult, ScoreError> {
    if !(0.0..=100.0).contains(&r.score) {
        return Err(ScoreError::Transient(format!("score out of range: {}", r.score)));
    }
    let phonemes = r
        .phonemes
        .into_iter()
        .map(|p| {
            let status = match pb::PhonemeStatus::try_from(p.status) {
                Ok(pb::PhonemeStatus::Correct) => PhonemeStatus::Correct,
                Ok(pb::PhonemeStatus::Substituted) => PhonemeStatus::Substituted,
                Ok(pb::PhonemeStatus::Missing) => PhonemeStatus::Missing,
                Ok(pb::PhonemeStatus::Extra) => PhonemeStatus::Extra,
                _ => {
                    return Err(ScoreError::Transient(format!(
                        "invalid phoneme status {}",
                        p.status
                    )));
                }
            };
            Ok(PhonemeScore {
                expected: p.expected,
                spoken: p.spoken,
                status,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ScoreResult {
        score: (r.score * 10.0).round() / 10.0,
        spoken_ipa: r.spoken_ipa,
        target_ipa: r.target_ipa,
        phonemes,
        model_version: r.model_version,
    })
}
