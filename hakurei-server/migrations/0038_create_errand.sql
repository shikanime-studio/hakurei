-- The errands that players have begun or done. Days are counted from 1970-01-01, in
-- UTC. A row without `done` is a message that the player carries; it is worth
-- nothing after its day.
CREATE TABLE errand (
    day    BIGINT NOT NULL,
    player BIGINT NOT NULL REFERENCES account (number),
    errand TEXT NOT NULL,
    done   BOOLEAN NOT NULL,
    PRIMARY KEY (day, player, errand)
);
