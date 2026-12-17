use utoipa::{
    Modify, OpenApi,
    openapi::security::{Http, HttpAuthScheme, SecurityScheme},
};

use crate::{
    auth::{jwt::Role, routes as auth},
    error::{FieldError, Problem},
    orgs,
    routes::health,
};

#[derive(OpenApi)]
#[openapi(
    info(title = "TalentaTalk API", version = "0.1.0", description = "API utama TalentaTalk v2"),
    paths(
        health::health,
        health::ready,
        auth::login,
        auth::refresh_session,
        auth::logout,
        auth::me,
        auth::change_password,
        orgs::list,
        orgs::create,
        orgs::update,
        orgs::create_admin,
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
    )),
    modifiers(&BearerAuth),
    tags(
        (name = "system", description = "Health & readiness"),
        (name = "auth", description = "Login, sesi, dan profil"),
        (name = "organizations", description = "Kelola organisasi (platform admin)"),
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
