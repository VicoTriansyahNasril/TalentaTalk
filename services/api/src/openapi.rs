use utoipa::{
    Modify, OpenApi,
    openapi::security::{Http, HttpAuthScheme, SecurityScheme},
};

use crate::{
    assessment::{self, placement, result, sessions},
    auth::{jwt::Role, routes as auth},
    catalog,
    error::{FieldError, Problem},
    materials::{self, exams, import as material_import, interview, pronunciation, topics},
    orgs,
    practice::attempts,
    routes::{health, metrics},
    scoring, talents,
};

#[derive(OpenApi)]
#[openapi(
    info(title = "TalentaTalk API", version = "0.1.0", description = "API utama TalentaTalk v2"),
    paths(
        health::health,
        health::ready,
        metrics::metrics,
        auth::login,
        auth::refresh_session,
        auth::logout,
        auth::me,
        auth::change_password,
        orgs::list,
        orgs::create,
        orgs::update,
        orgs::create_admin,
        talents::routes::list,
        talents::routes::create,
        talents::routes::detail,
        talents::routes::update,
        talents::routes::deactivate,
        talents::routes::activate,
        talents::import::import,
        talents::import::template,
        pronunciation::list,
        pronunciation::create,
        pronunciation::detail,
        pronunciation::update,
        pronunciation::remove,
        exams::list,
        exams::create,
        exams::detail,
        exams::update,
        exams::remove,
        exams::add_item,
        exams::update_item,
        exams::remove_item,
        exams::reorder_items,
        topics::list,
        topics::create,
        topics::detail,
        topics::update,
        topics::remove,
        interview::list,
        interview::create,
        interview::update,
        interview::remove,
        interview::reorder,
        material_import::import_pronunciation,
        material_import::pronunciation_template,
        material_import::import_exam_items,
        material_import::exam_items_template,
        material_import::import_questions,
        material_import::questions_template,
        catalog::categories,
        catalog::pronunciation_items,
        catalog::exam_sets,
        catalog::exam_set,
        catalog::conversation_topics,
        attempts::submit,
        attempts::list,
        attempts::detail,
        attempts::download_audio,
        sessions::start,
        sessions::list,
        sessions::detail,
        sessions::answer,
        sessions::finish,
        placement::status,
        placement::start,
        placement::skip,
        crate::realtime::ws::upgrade,
        crate::conversation::sessions::start,
        crate::conversation::sessions::list,
        crate::conversation::sessions::detail,
        crate::conversation::sessions::end,
        crate::conversation::submit::submit,
        crate::progress::routes::my_progress,
        crate::progress::routes::my_history,
        crate::progress::routes::talent_progress,
        crate::progress::routes::talent_history,
        crate::progress::routes::talent_exam_session,
        crate::progress::routes::talent_conversation,
        crate::progress::analytics::overview,
    ),
    components(schemas(
        health::Health,
        health::Readiness,
        health::Check,
        Problem,
        FieldError,
        Role,
        auth::LoginRequest,
        auth::RefreshRequest,
        auth::TokenResponse,
        auth::MeResponse,
        auth::OrgRef,
        auth::ChangePasswordRequest,
        orgs::Organization,
        orgs::CreateOrganization,
        orgs::UpdateOrganization,
        orgs::CreateMember,
        orgs::UserRef,
        talents::routes::TalentSummary,
        talents::routes::TalentDetail,
        talents::routes::CreateTalent,
        talents::routes::UpdateTalent,
        crate::sheet::ImportResult,
        crate::sheet::ImportReport,
        crate::sheet::RowError,
        materials::Scope,
        materials::PronunciationKind,
        materials::Difficulty,
        materials::TopicLevel,
        materials::ReorderRequest,
        pronunciation::PronunciationItem,
        pronunciation::CreatePronunciationItem,
        pronunciation::UpdatePronunciationItem,
        exams::ExamSet,
        exams::ExamSetDetail,
        exams::ExamItem,
        exams::CreateExamSet,
        exams::UpdateExamSet,
        exams::CreateExamItem,
        exams::UpdateExamItem,
        topics::ConversationTopic,
        topics::CreateConversationTopic,
        topics::UpdateConversationTopic,
        interview::InterviewQuestion,
        interview::CreateInterviewQuestion,
        interview::UpdateInterviewQuestion,
        catalog::CategorySummary,
        attempts::Attempt,
        attempts::AttemptStatus,
        attempts::AttemptError,
        attempts::SubmitAttemptForm,
        scoring::PhonemeScore,
        crate::realtime::RealtimeEvent,
        crate::conversation::submit::SubmitTurnForm,
        scoring::PhonemeStatus,
        assessment::ExamPurpose,
        assessment::SessionStatus,
        result::AnswerOutcome,
        result::WeakPhoneme,
        sessions::ExamSessionSummary,
        sessions::ExamSession,
        sessions::ExamAnswer,
        sessions::ExamResult,
        sessions::StartExam,
        sessions::AnswerForm,
        placement::PlacementState,
        placement::PlacementStatus,
        crate::progress::stats::ProgressStats,
        crate::progress::history::HistoryItem,
        crate::progress::history::HistoryKind,
        crate::progress::analytics::AnalyticsOverview,
    )),
    modifiers(&BearerAuth),
    tags(
        (name = "system", description = "Health & readiness"),
        (name = "auth", description = "Login, sesi, dan profil"),
        (name = "organizations", description = "Kelola organisasi (platform admin)"),
        (name = "talents", description = "Kelola talenta (admin organisasi)"),
        (name = "materials", description = "Kelola materi: pengucapan, ujian, topik, wawancara"),
        (name = "catalog", description = "Katalog materi (baca saja) untuk talenta"),
        (name = "practice", description = "Latihan pengucapan: unggah rekaman dan hasil penilaian"),
        (name = "exams", description = "Ujian pengucapan dan pre-test: sesi, jawaban, hasil, riwayat"),
        (name = "progress", description = "Statistik, riwayat, dan analitik"),
    )
)]
pub struct ApiDoc;

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(
                Http::builder()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Generated TypeScript clients key operations by id; duplicates silently mix up types.
    #[test]
    fn operation_ids_are_unique() {
        let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let mut ids: Vec<&str> = doc["paths"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|item| item.as_object().unwrap().values())
            .filter_map(|op| op.get("operationId").and_then(|v| v.as_str()))
            .collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total, "duplicate operationId in {ids:?}");
    }
}
