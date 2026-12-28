-- Two players who show each other what they would give. The items stay in their
-- bags until both agree, and then the trade is over.
CREATE TABLE trade (
    id       BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Counts the changes to what is offered. A player agrees to one revision.
    revision BIGINT NOT NULL DEFAULT 0
);

-- A trade has two of these, and a player is in one trade at a time.
CREATE TABLE trade_side (
    player BIGINT PRIMARY KEY REFERENCES account (number),
    trade  BIGINT NOT NULL REFERENCES trade (id) ON DELETE CASCADE,
    agreed BOOLEAN NOT NULL DEFAULT false,
    -- {"item_id": count, ...}
    items  JSONB NOT NULL DEFAULT '{}'
);

CREATE INDEX trade_side_trade ON trade_side (trade);

-- Players who want to trade with somebody. It counts for a minute.
CREATE TABLE trade_invite (
    guest BIGINT NOT NULL REFERENCES account (number),
    host  BIGINT NOT NULL REFERENCES account (number),
    sent  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (guest, host)
);
