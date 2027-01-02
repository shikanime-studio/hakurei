-- How good each player is at ranked duels. There is no row before the first one.
CREATE TABLE rank (
    player BIGINT PRIMARY KEY REFERENCES account (number),
    rating INT NOT NULL,
    won    BIGINT NOT NULL DEFAULT 0,
    lost   BIGINT NOT NULL DEFAULT 0,
    drawn  BIGINT NOT NULL DEFAULT 0
);

CREATE INDEX rank_rating ON rank (rating DESC);

-- Who waits in which battle for somebody to play a ranked duel with.
CREATE TABLE ranked_wait (
    player BIGINT PRIMARY KEY REFERENCES account (number),
    battle BIGINT NOT NULL REFERENCES battle (id) ON DELETE CASCADE,
    since  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX ranked_wait_battle ON ranked_wait (battle);

-- The ranked duels that are over, so that two players cannot lift each other. The
-- lower number comes first.
CREATE TABLE ranked_duel (
    battle BIGINT PRIMARY KEY,
    one    BIGINT NOT NULL REFERENCES account (number),
    other  BIGINT NOT NULL REFERENCES account (number),
    ended  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (one < other)
);

CREATE INDEX ranked_duel_pair ON ranked_duel (one, other, ended);
