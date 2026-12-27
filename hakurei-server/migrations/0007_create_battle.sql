-- One row per battle (ADR-010), replacing the single world checkpoint. The
-- server saves a battle before it answers the command that changed it.
CREATE TABLE battle (
    id       BIGINT PRIMARY KEY,
    -- Every save raises this by one and only succeeds on the value it read, so
    -- two servers holding the same battle cannot overwrite each other.
    revision BIGINT NOT NULL,
    -- The world as it was before the first turn, for playing again.
    start    JSONB NOT NULL,
    state    JSONB NOT NULL,
    created  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX battle_updated ON battle (updated);

DROP TABLE world_checkpoint;

-- Never written with anything but an empty list.
ALTER TABLE character_sheet DROP COLUMN unlocks;
