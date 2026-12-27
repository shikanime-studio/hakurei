-- The servers that are running (ADR-0011). Each one renews its own row, and a
-- row past `expires` counts as a server that died.
CREATE TABLE node (
    url     TEXT PRIMARY KEY,
    expires TIMESTAMPTZ NOT NULL
);

-- The zone each player stands in, and when they were last seen there.
CREATE TABLE location (
    subject TEXT PRIMARY KEY,
    zone    TEXT NOT NULL,
    seen    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX location_zone_seen ON location (zone, seen);

-- Random, and new each time a server loads the battle. A server whose value is
-- no longer here has lost the battle to another one.
ALTER TABLE battle ADD COLUMN claim BIGINT NOT NULL DEFAULT 0;

-- Only the hourly cleanup used it, and it made every save slower.
DROP INDEX battle_updated;
