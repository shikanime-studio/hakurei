-- The tables the SDK reads and writes. Copy them into the migrations of your
-- game.

-- The servers that are running (ADR-0011). Each one renews its own row, and a
-- row past `expires` counts as a server that died.
CREATE TABLE node (
    url     TEXT PRIMARY KEY,
    expires TIMESTAMPTZ NOT NULL
);

-- One such table for each kind of room, named like `Room::TABLE`.
CREATE TABLE room (
    id       BIGINT PRIMARY KEY,
    -- Every save raises this by one and only succeeds on the value it read, so
    -- two servers holding the same room cannot overwrite each other.
    revision BIGINT NOT NULL,
    -- Random, and new each time a server loads the room. A server whose value is
    -- no longer here has lost the room to another one.
    claim    BIGINT NOT NULL,
    -- `Room::Setup` and `Room::State`.
    start    JSONB NOT NULL,
    state    JSONB NOT NULL,
    updated  TIMESTAMPTZ NOT NULL DEFAULT now()
);
