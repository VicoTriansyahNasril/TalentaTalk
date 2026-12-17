use axum::{extract::Multipart, response::Response};

use crate::{auth::extract::AuthUser, error::ApiError};

pub async fn import_pronunciation(_auth: AuthUser, _m: Multipart) -> Result<Response, ApiError> {
    Err(ApiError::NotFound)
}

pub async fn pronunciation_template(_auth: AuthUser) -> Result<Response, ApiError> {
    Err(ApiError::NotFound)
}

pub async fn import_exam_items(_auth: AuthUser, _m: Multipart) -> Result<Response, ApiError> {
    Err(ApiError::NotFound)
}

pub async fn exam_items_template(_auth: AuthUser) -> Result<Response, ApiError> {
    Err(ApiError::NotFound)
}

pub async fn import_questions(_auth: AuthUser, _m: Multipart) -> Result<Response, ApiError> {
    Err(ApiError::NotFound)
}

pub async fn questions_template(_auth: AuthUser) -> Result<Response, ApiError> {
    Err(ApiError::NotFound)
}
