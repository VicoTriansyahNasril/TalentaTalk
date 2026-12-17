//! Pure result computation for exam sessions: total score, placement level and weak phonemes.

use std::collections::HashMap;

use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    materials::TopicLevel,
    scoring::{PhonemeScore, PhonemeStatus},
};

/// How one answer ended up, derived from its newest attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerOutcome {
    /// Not recorded (counts 0 once the session is finished: "dilewati").
    Unanswered,
    /// Recorded, scoring still queued or running.
    Pending,
    Scored,
    /// Scoring failed (bad audio, AI down too long); left out of the score.
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Computed {
    /// `None` when no answer could be scored at all.
    pub score: Option<f32>,
    pub scored: i32,
    pub skipped: i32,
    pub failed: i32,
    pub pending: i32,
}

/// `round1(Σ scored / (n − failed))`; unanswered answers count 0, failed ones are left out.
pub fn compute(answers: &[(AnswerOutcome, Option<f32>)]) -> Computed {
    let mut c = Computed {
        score: None,
        scored: 0,
        skipped: 0,
        failed: 0,
        pending: 0,
    };
    let mut sum = 0.0_f64;
    for (outcome, score) in answers {
        match outcome {
            AnswerOutcome::Scored => {
                c.scored += 1;
                sum += f64::from(score.unwrap_or(0.0));
            }
            AnswerOutcome::Unanswered => c.skipped += 1,
            AnswerOutcome::Failed => c.failed += 1,
            AnswerOutcome::Pending => c.pending += 1,
        }
    }
    let denominator = c.scored + c.skipped + c.pending;
    if c.scored > 0 && denominator > 0 {
        c.score = Some(round1(sum / f64::from(denominator)));
    } else if c.scored == 0 && c.skipped > 0 && c.pending == 0 {
        // Nothing recorded at all is a real 0, not "unscorable".
        c.score = Some(0.0);
    }
    c
}

fn round1(x: f64) -> f32 {
    ((x * 10.0).round() / 10.0) as f32
}

/// Starting level from a placement score.
pub fn level_for(score: f32) -> TopicLevel {
    if score < 50.0 {
        TopicLevel::Beginner
    } else if score < 75.0 {
        TopicLevel::Intermediate
    } else {
        TopicLevel::Advanced
    }
}

/// A target phoneme the talent got wrong at least once in this session.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct WeakPhoneme {
    pub phoneme: String,
    /// Times it was substituted or missing.
    pub errors: i32,
    /// Times it was expected.
    pub occurrences: i32,
    /// `errors / occurrences`, 0–1 (two decimals).
    pub error_rate: f32,
}

pub const WEAK_PHONEME_LIMIT: usize = 10;

/// Aggregates per expected phoneme (extras have none and are ignored); worst first.
pub fn weak_phonemes<'a>(phonemes: impl IntoIterator<Item = &'a PhonemeScore>) -> Vec<WeakPhoneme> {
    let mut stats: HashMap<&str, (i32, i32)> = HashMap::new();
    for p in phonemes {
        if p.expected.is_empty() || p.status == PhonemeStatus::Extra {
            continue;
        }
        let entry = stats.entry(p.expected.as_str()).or_default();
        entry.1 += 1;
        if p.status != PhonemeStatus::Correct {
            entry.0 += 1;
        }
    }
    let mut out: Vec<WeakPhoneme> = stats
        .into_iter()
        .filter(|(_, (errors, _))| *errors > 0)
        .map(|(phoneme, (errors, occurrences))| WeakPhoneme {
            phoneme: phoneme.to_owned(),
            errors,
            occurrences,
            error_rate: ((f64::from(errors) / f64::from(occurrences) * 100.0).round() / 100.0) as f32,
        })
        .collect();
    out.sort_by(|a, b| {
        b.error_rate
            .total_cmp(&a.error_rate)
            .then(b.errors.cmp(&a.errors))
            .then(a.phoneme.cmp(&b.phoneme))
    });
    out.truncate(WEAK_PHONEME_LIMIT);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use AnswerOutcome::*;

    #[test]
    fn score_skips_failed_and_counts_unanswered_as_zero() {
        let c = compute(&[
            (Scored, Some(80.0)),
            (Scored, Some(61.0)),
            (Unanswered, None),
            (Failed, None),
        ]);
        assert_eq!(c.score, Some(47.0)); // (80 + 61 + 0) / 3
        assert_eq!((c.scored, c.skipped, c.failed, c.pending), (2, 1, 1, 0));
        assert_eq!(compute(&[(Scored, Some(33.33))]).score, Some(33.3));
    }

    #[test]
    fn all_failed_has_no_score_but_all_skipped_is_zero() {
        assert_eq!(compute(&[(Failed, None), (Failed, None)]).score, None);
        assert_eq!(compute(&[(Unanswered, None), (Failed, None)]).score, Some(0.0));
        let pending = compute(&[(Scored, Some(90.0)), (Pending, None)]);
        assert_eq!(pending.pending, 1);
    }

    #[test]
    fn level_thresholds() {
        assert_eq!(level_for(0.0), TopicLevel::Beginner);
        assert_eq!(level_for(49.9), TopicLevel::Beginner);
        assert_eq!(level_for(50.0), TopicLevel::Intermediate);
        assert_eq!(level_for(74.9), TopicLevel::Intermediate);
        assert_eq!(level_for(75.0), TopicLevel::Advanced);
        assert_eq!(level_for(100.0), TopicLevel::Advanced);
    }

    #[test]
    fn weak_phonemes_rank_by_error_rate() {
        let p = |e: &str, status| PhonemeScore {
            expected: e.into(),
            spoken: String::new(),
            status,
        };
        let all = vec![
            p("θ", PhonemeStatus::Substituted),
            p("θ", PhonemeStatus::Missing),
            p("ɪ", PhonemeStatus::Correct),
            p("ɪ", PhonemeStatus::Substituted),
            p("k", PhonemeStatus::Correct),
            p("", PhonemeStatus::Extra),
            p("ð", PhonemeStatus::Substituted),
        ];
        let weak = weak_phonemes(&all);
        let names: Vec<&str> = weak.iter().map(|w| w.phoneme.as_str()).collect();
        assert_eq!(names, ["θ", "ð", "ɪ"]); // θ 2/2, ð 1/1, ɪ 1/2; k never wrong
        assert_eq!(weak[0].errors, 2);
        assert_eq!(weak[2].error_rate, 0.5);
    }
}
