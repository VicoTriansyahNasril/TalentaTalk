use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;

/// RFC 9457 problem details.
#[derive(Debug, Serialize, ToSchema)]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Field-level validation errors (422 only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<FieldError>>,
}

/// One invalid input field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

impl FieldError {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden")]
    Forbidden,
    #[error("not found")]
    NotFound,
    /// 404 with an explanation for the user (e.g. "Pre-test belum tersedia").
    #[error("not found: {0}")]
    NotFoundDetail(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("validation failed")]
    Validation(Vec<FieldError>),
    #[error("too many requests")]
    TooManyRequests { retry_after: u64 },
    #[error("payload too large")]
    PayloadTooLarge,
    /// 503 with an explanation (a dependency such as object storage is down).
    #[error("unavailable: {0}")]
    Unavailable(String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl ApiError {
    pub fn field(field: &str, message: &str) -> Self {
        Self::Validation(vec![FieldError::new(field, message)])
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        Self::Internal(err.into())
    }
}

impl From<crate::storage::StoreError> for ApiError {
    fn from(err: crate::storage::StoreError) -> Self {
        tracing::error!(error = %err, "object store error");
        Self::Unavailable("Penyimpanan rekaman sedang tidak tersedia. Coba lagi sebentar lagi.".into())
    }
}

/// Postgres unique-violation (23505) check, for mapping duplicates to 409.
pub fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(err, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, title, detail, errors) = match self {
            ApiError::BadRequest(d) => (StatusCode::BAD_REQUEST, "Bad Request", Some(d), None),
            ApiError::Unauthorized => (StatusCode::UNAUTHORIZED, "Unauthorized", None, None),
            ApiError::Forbidden => (StatusCode::FORBIDDEN, "Forbidden", None, None),
            ApiError::NotFound => (StatusCode::NOT_FOUND, "Not Found", None, None),
            ApiError::NotFoundDetail(d) => (StatusCode::NOT_FOUND, "Not Found", Some(d), None),
            ApiError::Conflict(d) => (StatusCode::CONFLICT, "Conflict", Some(d), None),
            ApiError::Validation(errs) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Validation Failed",
                None,
                Some(errs),
            ),
            ApiError::TooManyRequests { retry_after } => {
                let mut res = problem(StatusCode::TOO_MANY_REQUESTS, "Too Many Requests", None, None);
                if let Ok(v) = HeaderValue::from_str(&retry_after.to_string()) {
                    res.headers_mut().insert(header::RETRY_AFTER, v);
                }
                return res;
            }
            ApiError::PayloadTooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "Payload Too Large", None, None),
            ApiError::Unavailable(d) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "Service Unavailable",
                Some(d),
                None,
            ),
            ApiError::Internal(err) => {
                tracing::error!(error = ?err, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal Server Error",
                    None,
                    None,
                )
            }
        };
        problem(status, title, detail, errors)
    }
}

fn problem(
    status: StatusCode,
    title: &str,
    detail: Option<String>,
    errors: Option<Vec<FieldError>>,
) -> Response {
    let body = Problem {
        kind: "about:blank".into(),
        title: title.into(),
        status: status.as_u16(),
        detail,
        errors,
    };
    let mut res = (status, Json(body)).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/problem+json"),
    );
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[tokio::test]
    async fn validation_is_422_problem_json_with_errors() {
        let res = ApiError::field("email", "Email tidak valid").into_response();
        assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(res.headers()[header::CONTENT_TYPE], "application/problem+json");
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["status"], 422);
        assert_eq!(json["errors"][0]["field"], "email");
        assert_eq!(json["errors"][0]["message"], "Email tidak valid");
    }

    #[tokio::test]
    async fn too_many_requests_sets_retry_after() {
        let res = ApiError::TooManyRequests { retry_after: 42 }.into_response();
        assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(res.headers()[header::RETRY_AFTER], "42");
    }
}
