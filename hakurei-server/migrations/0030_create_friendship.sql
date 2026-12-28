-- Friends, and those who asked to be. One row for each pair, whoever asked.
CREATE TABLE friendship (
    asker    BIGINT NOT NULL REFERENCES account (number),
    friend   BIGINT NOT NULL REFERENCES account (number),
    asked    TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- NULL until the friend agrees.
    accepted TIMESTAMPTZ,
    PRIMARY KEY (asker, friend),
    CHECK (asker <> friend)
);

CREATE UNIQUE INDEX friendship_pair
    ON friendship (LEAST(asker, friend), GREATEST(asker, friend));
CREATE INDEX friendship_friend ON friendship (friend);
