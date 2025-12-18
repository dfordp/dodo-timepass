use axum::{
    async_trait,
    extract::{FromRequestParts, State},
    http::{request::Parts, StatusCode},
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::types::AuthContext;

/// Extractor that enforces API-key authentication
#[async_trait]
impl<S> FromRequestParts<S> for AuthContext
where
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        // 1. Get DB pool from app state
        let State(pool) = State::<PgPool>::from_request_parts(parts, state)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        // 2. Read X-API-Key header
        let raw_key = parts
            .headers
            .get("X-API-Key")
            .and_then(|v| v.to_str().ok())
            .ok_or(StatusCode::UNAUTHORIZED)?;

        // 3. Hash API key
        let key_hash = hash_api_key(raw_key);

        // 4. Fetch business_id
        let record = sqlx::query!(
            r#"
            SELECT business_id
            FROM api_keys
            WHERE key_hash = $1
              AND revoked_at IS NULL
            "#,
            key_hash
        )
        .fetch_optional(&pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let business_id: Uuid = record
            .ok_or(StatusCode::UNAUTHORIZED)?
            .business_id;

        // 5. Return auth context
        Ok(AuthContext { business_id })
    }
}

/// Hash API key using SHA-256
fn hash_api_key(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    format!("{:x}", hasher.finalize())
}
