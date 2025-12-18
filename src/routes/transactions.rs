use axum::{
    extract::State,
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::types::AuthContext;

#[derive(Deserialize)]
pub struct CreateTransactionRequest {
    pub transaction_type: TransactionType,
    pub source_account_id: Option<Uuid>,
    pub destination_account_id: Option<Uuid>,
    pub currency: String,
    pub amount: i64,
    pub idempotency_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransactionType {
    Credit,
    Debit,
    Transfer,
}

#[derive(Serialize)]
pub struct CreateTransactionResponse {
    pub transaction_id: Uuid,
}

pub async fn create_transaction(
    auth: AuthContext,
    State(pool): State<PgPool>,
    Json(req): Json<CreateTransactionRequest>,
) -> Result<Json<CreateTransactionResponse>, StatusCode> {
    // -----------------------------
    // Basic validation
    // -----------------------------
    if req.amount <= 0 {
        return Err(StatusCode::BAD_REQUEST);
    }

    match req.transaction_type {
        TransactionType::Credit => {
            if req.destination_account_id.is_none() {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
        TransactionType::Debit => {
            if req.source_account_id.is_none() {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
        TransactionType::Transfer => {
            if req.source_account_id.is_none()
                || req.destination_account_id.is_none()
            {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
    }

    if req.source_account_id.is_some()
        && req.source_account_id == req.destination_account_id
    {
        return Err(StatusCode::BAD_REQUEST);
    }

    let transaction_id = Uuid::new_v4();

    // -----------------------------
    // Start DB transaction
    // -----------------------------
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // -----------------------------
    // Idempotency check
    // -----------------------------
    if let Some(ref key) = req.idempotency_key {
        let existing = sqlx::query!(
            r#"
            SELECT id
            FROM transactions
            WHERE idempotency_key = $1
            "#,
            key
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        if let Some(row) = existing {
            tx.rollback().await.ok();
            return Ok(Json(CreateTransactionResponse {
                transaction_id: row.id,
            }));
        }
    }

    // -----------------------------
    // Helper: lock & validate account
    // -----------------------------
    let lock_account = |account_id: Uuid| async {
        sqlx::query!(
            r#"
            SELECT ab.balance
            FROM accounts a
            JOIN account_balances ab ON ab.account_id = a.id
            WHERE a.id = $1
              AND a.business_id = $2
              AND ab.currency = $3
            FOR UPDATE
            "#,
            account_id,
            auth.business_id,
            req.currency
        )
        .fetch_optional(&mut *tx)
        .await
    };

    // -----------------------------
    // Debit source account
    // -----------------------------
    if let Some(source_id) = req.source_account_id {
        let record = lock_account(source_id)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let record = record.ok_or(StatusCode::NOT_FOUND)?;

        if record.balance < req.amount {
            return Err(StatusCode::BAD_REQUEST);
        }

        sqlx::query!(
            r#"
            UPDATE account_balances
            SET balance = balance - $1
            WHERE account_id = $2 AND currency = $3
            "#,
            req.amount,
            source_id,
            req.currency
        )
        .execute(&mut *tx)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }

    // -----------------------------
    // Credit destination account
    // -----------------------------
    if let Some(dest_id) = req.destination_account_id {
        lock_account(dest_id)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;

        sqlx::query!(
            r#"
            UPDATE account_balances
            SET balance = balance + $1
            WHERE account_id = $2 AND currency = $3
            "#,
            req.amount,
            dest_id,
            req.currency
        )
        .execute(&mut *tx)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }

    // -----------------------------
    // Insert ledger entry
    // -----------------------------
    sqlx::query!(
        r#"
        INSERT INTO transactions (
            id,
            type,
            source_account_id,
            destination_account_id,
            currency,
            amount,
            idempotency_key
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
        transaction_id,
        match req.transaction_type {
            TransactionType::Credit => "credit",
            TransactionType::Debit => "debit",
            TransactionType::Transfer => "transfer",
        },
        req.source_account_id,
        req.destination_account_id,
        req.currency,
        req.amount,
        req.idempotency_key
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // -----------------------------
    // Enqueue webhook deliveries
    // -----------------------------
    let payload = serde_json::json!({
        "event": "transaction.created",
        "transaction_id": transaction_id,
        "amount": req.amount,
        "currency": req.currency
    });

    sqlx::query!(
        r#"
        INSERT INTO webhook_deliveries (
            id,
            webhook_endpoint_id,
            event_type,
            payload,
            status
        )
        SELECT
            gen_random_uuid(),
            we.id,
            'transaction.created',
            $1,
            'pending'
        FROM webhook_endpoints we
        WHERE we.business_id = $2
          AND we.active = true
        "#,
        payload,
        auth.business_id
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // -----------------------------
    // Commit
    // -----------------------------
    tx.commit()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(CreateTransactionResponse {
        transaction_id,
    }))
}
