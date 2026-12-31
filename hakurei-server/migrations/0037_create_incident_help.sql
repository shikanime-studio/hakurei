-- How many duels a player won against the incident of a week before it was over,
-- and whether they were at the feast after it. How far everybody has come is not
-- stored: it is the number of won duels in duel_count (0035).
CREATE TABLE incident_help (
    week    BIGINT NOT NULL,
    player  BIGINT NOT NULL REFERENCES account (number),
    won     BIGINT NOT NULL CHECK (won > 0),
    feasted BOOLEAN NOT NULL DEFAULT false,
    PRIMARY KEY (week, player)
);
