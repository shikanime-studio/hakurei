-- Nothing ever read or wrote this table (0006).
DROP TABLE market_order;

-- What players sell on the market: several of one item, bought all at once. The
-- items leave the seller's bag when the lot is made.
CREATE TABLE lot (
    id      BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    seller  BIGINT NOT NULL REFERENCES account (number),
    item_id TEXT NOT NULL,
    count   BIGINT NOT NULL CHECK (count > 0),
    -- For all of them together, in offerings.
    price   BIGINT NOT NULL CHECK (price > 0),
    listed  TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Sold lots stay for a while, so that the seller sees what became of them.
    sold    TIMESTAMPTZ
);

CREATE INDEX lot_seller ON lot (seller);
-- The cheapest of an item first.
CREATE INDEX lot_open ON lot (item_id, (price::float8 / count), id) WHERE sold IS NULL;
