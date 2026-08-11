-- Single-row checkpoint table for the authoritative world state (ADR-004).
-- Mirrors the schema previously created inline in persistence.rs; kept
-- idempotent so databases that predate sqlx migrations are unaffected.
CREATE TABLE IF NOT EXISTS world_checkpoint (
    id       SMALLINT PRIMARY KEY DEFAULT 0,
    snapshot JSONB   NOT NULL,
    tick     BIGINT  NOT NULL,
    updated  TIMESTAMPTZ NOT NULL DEFAULT now()
);
