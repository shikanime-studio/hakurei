-- What the newspaper prints. Weeks are counted from the first issue (news.rs),
-- and the issue of a week comes out when it is over.

-- Who won a duel before anybody else in Gensokyo did.
CREATE TABLE first_win (
    scenario TEXT PRIMARY KEY,
    week     BIGINT NOT NULL,
    -- account (number). Two of them fought together.
    winners  BIGINT[] NOT NULL
);

CREATE INDEX first_win_week ON first_win (week);

-- How the duels of a week ended. A duel that two players fight counts once.
CREATE TABLE duel_count (
    week     BIGINT NOT NULL,
    scenario TEXT NOT NULL,
    won      BIGINT NOT NULL DEFAULT 0,
    lost     BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (week, scenario)
);

-- What players put into the donation box of the shrine.
CREATE TABLE donation (
    week      BIGINT NOT NULL,
    player    BIGINT NOT NULL REFERENCES account (number),
    offerings BIGINT NOT NULL CHECK (offerings > 0),
    PRIMARY KEY (week, player)
);
