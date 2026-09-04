-- #185 slice 1: economy data model — inventory, recipes, market stub.

-- Per-account item holdings.
CREATE TABLE IF NOT EXISTS inventory (
    subject  TEXT NOT NULL REFERENCES account(subject),
    item_id  TEXT NOT NULL,
    qty      BIGINT NOT NULL DEFAULT 0 CHECK (qty >= 0),
    PRIMARY KEY (subject, item_id)
);

-- Static recipe table (seeded by the server, not user-editable).
CREATE TABLE IF NOT EXISTS recipe (
    output_item TEXT PRIMARY KEY,
    inputs      JSONB NOT NULL,          -- {"item_id": qty, ...}
    profession  TEXT NOT NULL,
    skill_req   BIGINT NOT NULL DEFAULT 1
);

-- Market/exchange stub: resting orders, no matching engine yet.
CREATE TABLE IF NOT EXISTS market_order (
    order_id  BIGSERIAL PRIMARY KEY,
    subject   TEXT NOT NULL REFERENCES account(subject),
    item_id   TEXT NOT NULL,
    side      TEXT NOT NULL CHECK (side IN ('buy','sell')),
    price     BIGINT NOT NULL CHECK (price > 0),
    qty       BIGINT NOT NULL CHECK (qty > 0),
    created   TIMESTAMPTZ NOT NULL DEFAULT now()
);
