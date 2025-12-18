use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::types::AuthContext;

#[derive(Deserialize)]
pub struct CreateAccountRequest {
    pub currency: String,
}

#[derive(Serialize)]
pub struct CreateAccountResponse {
    pub account_id: Uuid,
}

#[derive(Serialize)]
pub struct BalanceResponse {
    pub account_id: Uuid,
    pub currency: String,
    pub balance: i64,
}

/// POST /accounts
pub async fn create_account(
    auth: AuthContext,
    State(pool): State<PgPool>,
    Json(req): Json<CreateAccountRequest>,
) -> Result<Json<CreateAccountResponse>, StatusCode> {
    let account_id = Uuid::new_v4();

    let mut tx = pool
        .begin()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // 1. Insert account
    sqlx::query!(
        r#"
        INSERT INTO accounts (id, business_id, status)
        VALUES ($1, $2, 'active')
        "#,
        account_id,
        auth.business_id
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // 2. Insert initial balance
    sqlx::query!(
        r#"
        INSERT INTO account_balances (account_id, currency, balance)
        VALUES ($1, $2, 0)
        "#,
        account_id,
        req.currency
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    tx.commit()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(CreateAccountResponse { account_id }))
}

/// GET /accounts/{id}/balance
pub async fn get_balance(
    auth: AuthContext,
    State(pool): State<PgPool>,
    Path(account_id): Path<Uuid>,
) -> Result<Json<BalanceResponse>, StatusCode> {
    let record = sqlx::query!(
        r#"
        SELECT ab.currency, ab.balance
        FROM accounts a
        JOIN account_balances ab ON ab.account_id = a.id
        WHERE a.id = $1
          AND a.business_id = $2
        "#,
        account_id,
        auth.business_id
    )
    .fetch_optional(&pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let record = record.ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(BalanceResponse {
        account_id,
        currency: record.currency,
        balance: record.balance,
    }))
}
