//! `talentatalk-api seed-default-placement`: a global placement (pre-test) set for fresh
//! installations, so onboarding works before anyone has written one. Created only when no
//! global placement set exists (active or not), so a removed or replaced set is never brought
//! back. Content lives here, not in a migration, so deployments with their own sets stay clean.

use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::placement::PLACEMENT_CATEGORIES;
use crate::db::{self, AuditEntry};

pub const TITLE: &str = "Pre-test Bawaan";
pub const CATEGORY: &str = "placement";

/// Sentences with their target IPA (gruut inventory, as the wav2vec2 recognizer outputs).
pub const SENTENCES: [(&str, &str); 10] = [
    ("Good morning, everyone.", "ɡʊd ˈmɔɹnɪŋ ˈɛvɹiˌwʌn"),
    ("I work in a big team.", "aɪ wɝk ɪn ə bɪɡ tim"),
    (
        "Please send me the report today.",
        "pliz sɛnd mi ðə ɹɪˈpɔɹt təˈdeɪ",
    ),
    ("Thank you for your time.", "θæŋk ju fɔɹ jɔɹ taɪm"),
    (
        "The meeting starts at three o'clock.",
        "ðə ˈmitɪŋ stɑɹts æt θɹi əˈklɑk",
    ),
    (
        "Could you repeat the question, please?",
        "kʊd ju ɹɪˈpit ðə ˈkwɛstʃən pliz",
    ),
    (
        "I think this project is very important.",
        "aɪ θɪŋk ðɪs ˈpɹɑdʒɛkt ɪz ˈvɛɹi ɪmˈpɔɹtənt",
    ),
    ("We should check the data again.", "wi ʃʊd tʃɛk ðə ˈdeɪtə əˈɡɛn"),
    ("She usually travels by train.", "ʃi ˈjuʒuəli ˈtɹævəlz baɪ tɹeɪn"),
    (
        "Our customers want faster service.",
        "aʊɚ ˈkʌstəmɚz wɑnt ˈfæstɚ ˈsɝvɪs",
    ),
];

/// Creates the set; `Ok(Some(id))` when created, `Ok(None)` when a global placement set exists.
pub async fn seed(pool: &PgPool) -> Result<Option<Uuid>, sqlx::Error> {
    let mut tx = db::platform(pool, None).await?;
    // One seeder at a time (two API instances starting together).
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('seed-default-placement'))")
        .execute(&mut *tx)
        .await?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM exam_sets
                        WHERE organization_id IS NULL AND lower(btrim(category)) = ANY($1))",
    )
    .bind(PLACEMENT_CATEGORIES)
    .fetch_one(&mut *tx)
    .await?;
    if exists {
        tx.rollback().await?;
        return Ok(None);
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO exam_sets (organization_id, category, title) VALUES (NULL, $1, $2) RETURNING id",
    )
    .bind(CATEGORY)
    .bind(TITLE)
    .fetch_one(&mut *tx)
    .await?;
    for (i, (sentence, ipa)) in SENTENCES.iter().enumerate() {
        sqlx::query("INSERT INTO exam_items (exam_set_id, sentence, ipa, position) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(sentence)
            .bind(ipa)
            .bind(i as i32 + 1)
            .execute(&mut *tx)
            .await?;
    }
    db::audit(
        &mut tx,
        AuditEntry {
            org: None,
            actor: None,
            action: "exam_set.seed_default_placement",
            target_type: "exam_set",
            target_id: Some(id),
            metadata: json!({ "title": TITLE, "items": SENTENCES.len() }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Some(id))
}
