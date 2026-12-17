use utoipa::OpenApi;

use crate::{error::Problem, routes::health};

#[derive(OpenApi)]
#[openapi(
    info(title = "TalentaTalk API", version = "0.1.0", description = "API utama TalentaTalk v2"),
    paths(health::health, health::ready),
    components(schemas(health::Health, health::Readiness, health::Check, Problem)),
    tags((name = "system", description = "Health & readiness"))
)]
pub struct ApiDoc;
