-- Add migration script here
-- =========================
-- Businesses
-- =========================
CREATE TABLE businesses (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('active', 'disabled')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- =========================
-- API Keys
-- =========================
CREATE TABLE api_keys (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL,
    key_hash TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoked_at TIMESTAMPTZ,

    CONSTRAINT fk_api_keys_business
        FOREIGN KEY (business_id)
        REFERENCES businesses(id)
        ON DELETE RESTRICT
);

CREATE INDEX idx_api_keys_business_id
    ON api_keys(business_id);

CREATE UNIQUE INDEX idx_api_keys_active_key_hash
    ON api_keys(key_hash)
    WHERE revoked_at IS NULL;

-- =========================
-- Accounts (identity only)
-- =========================
CREATE TABLE accounts (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('active', 'closed')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT fk_accounts_business
        FOREIGN KEY (business_id)
        REFERENCES businesses(id)
        ON DELETE RESTRICT
);

CREATE INDEX idx_accounts_business_id
    ON accounts(business_id);

-- =========================
-- Account Balances (cached state)
-- =========================
CREATE TABLE account_balances (
    account_id UUID NOT NULL,
    currency TEXT NOT NULL,
    balance BIGINT NOT NULL CHECK (balance >= 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    PRIMARY KEY (account_id, currency),

    CONSTRAINT fk_balances_account
        FOREIGN KEY (account_id)
        REFERENCES accounts(id)
        ON DELETE RESTRICT
);

-- =========================
-- Transactions (ledger)
-- =========================
CREATE TABLE transactions (
    id UUID PRIMARY KEY,
    type TEXT NOT NULL CHECK (type IN ('credit', 'debit', 'transfer')),
    source_account_id UUID,
    destination_account_id UUID,
    currency TEXT NOT NULL,
    amount BIGINT NOT NULL CHECK (amount > 0),
    idempotency_key TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT fk_tx_source_account
        FOREIGN KEY (source_account_id)
        REFERENCES accounts(id)
        ON DELETE RESTRICT,

    CONSTRAINT fk_tx_destination_account
        FOREIGN KEY (destination_account_id)
        REFERENCES accounts(id)
        ON DELETE RESTRICT,

    CONSTRAINT chk_tx_not_self
        CHECK (
            source_account_id IS NULL
            OR destination_account_id IS NULL
            OR source_account_id <> destination_account_id
        )
);

CREATE INDEX idx_transactions_source_account
    ON transactions(source_account_id);

CREATE INDEX idx_transactions_destination_account
    ON transactions(destination_account_id);

CREATE UNIQUE INDEX idx_transactions_idempotency
    ON transactions(idempotency_key)
    WHERE idempotency_key IS NOT NULL;

-- =========================
-- Webhook Endpoints
-- =========================
CREATE TABLE webhook_endpoints (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL,
    url TEXT NOT NULL,
    secret TEXT NOT NULL,
    active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT fk_webhook_business
        FOREIGN KEY (business_id)
        REFERENCES businesses(id)
        ON DELETE RESTRICT
);

CREATE INDEX idx_webhook_endpoints_business_id
    ON webhook_endpoints(business_id);

-- =========================
-- Webhook Deliveries
-- =========================
CREATE TABLE webhook_deliveries (
    id UUID PRIMARY KEY,
    webhook_endpoint_id UUID NOT NULL,
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'delivered', 'failed')),
    attempt_count INT NOT NULL DEFAULT 0,
    last_attempt_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT fk_webhook_delivery_endpoint
        FOREIGN KEY (webhook_endpoint_id)
        REFERENCES webhook_endpoints(id)
        ON DELETE RESTRICT
);

CREATE INDEX idx_webhook_deliveries_status
    ON webhook_deliveries(status);
