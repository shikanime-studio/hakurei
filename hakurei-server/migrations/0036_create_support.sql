-- The side that a player supports, and the week in which they last chose one.
CREATE TABLE support (
    player BIGINT PRIMARY KEY REFERENCES account (number),
    side   TEXT,
    week   BIGINT NOT NULL
);

-- The faith that a player has earned for a side in a contested region. Weeks are
-- those of the newspaper (0035). There is a row for each player, not one for each
-- side, so that duels that end together do not wait for each other.
CREATE TABLE faith (
    week   BIGINT NOT NULL,
    zone   TEXT NOT NULL,
    side   TEXT NOT NULL,
    player BIGINT NOT NULL REFERENCES account (number),
    earned BIGINT NOT NULL CHECK (earned > 0),
    PRIMARY KEY (week, zone, side, player)
);
