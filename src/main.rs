use axum::{
    routing::{get, post},
    Router,
};
use dotenvy::dotenv;
use sqlx::PgPool;
use std::env;

use transaction_service::routes::{accounts, transactions};
use transaction_service::services::webhook_dispatcher;

let dispatcher_pool = pool.clone();
tokio::spawn(async move {
    webhook_dispatcher::dispatch_pending_webhooks(dispatcher_pool).await;
});

#[tokio::main]
async fn main() {
    // Load .env
    dotenv().ok();

    // Read database URL
    let database_url =
        env::var("DATABASE_URL").expect("DATABASE_URL must be set");

    // Create DB pool
    let pool = PgPool::connect(&database_url)
        .await
        .expect("Failed to connect to database");

    // Build router
    let app = Router::new()
        // Public health check
        .route("/health", get(|| async { "ok" }))
        // Accounts API (protected via AuthContext extractor)
        .route("/accounts", post(accounts::create_account))
        .route(
            "/accounts/:id/balance",
            get(accounts::get_balance),
        )
        .route("/transactions", post(transactions::create_transaction))
        // Shared application state
        .with_state(pool);

    // Start server
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000")
        .await
        .expect("Failed to bind address");

    axum::serve(listener, app)
        .await
        .expect("Server error");
}
