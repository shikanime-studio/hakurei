-- Who does not want to hear from whom. The one who is blocked is not told.
CREATE TABLE block (
    player  BIGINT NOT NULL REFERENCES account (number),
    blocked BIGINT NOT NULL REFERENCES account (number),
    since   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (player, blocked),
    CHECK (player <> blocked)
);

CREATE INDEX block_blocked ON block (blocked);

-- What players say about others, for whoever runs the game (docs/moderation.md).
CREATE TABLE report (
    id       BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    reporter BIGINT NOT NULL REFERENCES account (number),
    reported BIGINT NOT NULL REFERENCES account (number),
    -- What the reported player was called then.
    name     TEXT NOT NULL,
    reason   TEXT NOT NULL,
    note     TEXT NOT NULL,
    -- What the reporter's client had heard from them. The server keeps no chat,
    -- so nobody has checked these.
    heard    TEXT[] NOT NULL,
    created  TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- NULL until somebody has looked at it.
    closed   TIMESTAMPTZ
);

CREATE INDEX report_reporter ON report (reporter, created);
CREATE INDEX report_open ON report (created) WHERE closed IS NULL;
