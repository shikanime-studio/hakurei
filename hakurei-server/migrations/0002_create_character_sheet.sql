-- Character sheets (#79/#90): account-level progression per session subject.
-- Separate from the in-battle entity: the sheet configures spawns, it is not
-- part of the authoritative sim (ADR-001 invariant).
CREATE TABLE IF NOT EXISTS character_sheet (
    subject   TEXT PRIMARY KEY,
    level     BIGINT NOT NULL DEFAULT 1,
    xp        BIGINT NOT NULL DEFAULT 0,
    unlocks   JSONB  NOT NULL DEFAULT '[]',
    updated   TIMESTAMPTZ NOT NULL DEFAULT now()
);
