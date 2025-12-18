use hmac::{Hmac, Mac};
use sha2::Sha256;
use sqlx::PgPool;
use std::time::Duration;

type HmacSha256 = Hmac<Sha256>;

pub async fn dispatch_pending_webhooks(pool: PgPool) {
    loop {
        if let Err(e) = process_batch(&pool).await {
            eprintln!("webhook dispatcher error: {:?}", e);
        }

        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn process_batch(pool: &PgPool) -> Result<(), sqlx::Error> {
    let deliveries = sqlx::query!(
        r#"
        SELECT
            wd.id,
            wd.payload,
            we.url,
            we.secret
        FROM webhook_deliveries wd
        JOIN webhook_endpoints we
            ON wd.webhook_endpoint_id = we.id
        WHERE wd.status = 'pending'
        ORDER BY wd.created_at
        LIMIT 10
        FOR UPDATE SKIP LOCKED
        "#
    )
    .fetch_all(pool)
    .await?;

    for d in deliveries {
        let success = send_webhook(
            &d.url,
            &d.secret,
            &d.payload,
        )
        .await;

        if success {
            sqlx::query!(
                r#"
                UPDATE webhook_deliveries
                SET status = 'delivered'
                WHERE id = $1
                "#,
                d.id
            )
            .execute(pool)
            .await?;
        } else {
            sqlx::query!(
                r#"
                UPDATE webhook_deliveries
                SET
                    status = 'failed',
                    attempt_count = attempt_count + 1,
                    last_attempt_at = now()
                WHERE id = $1
                "#,
                d.id
            )
            .execute(pool)
            .await?;
        }
    }

    Ok(())
}

async fn send_webhook(
    url: &str,
    secret: &str,
    payload: &serde_json::Value,
) -> bool {
    let body = match serde_json::to_vec(payload) {
        Ok(b) => b,
        Err(_) => return false,
    };

    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes())
            .expect("HMAC init failed");
    mac.update(&body);
    let signature = hex::encode(mac.finalize().into_bytes());

    let client = reqwest::Client::new();

    let resp = client
        .post(url)
        .header("X-Signature", signature)
        .json(payload)
        .send()
        .await;

    matches!(resp, Ok(r) if r.status().is_success())
}
