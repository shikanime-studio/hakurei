-- The battle a player fights in the world. They stay at its encounter until it
-- ends or they give up, and return to it when they sign in again. Practice
-- battles do not count.
ALTER TABLE location
    ADD COLUMN battle BIGINT REFERENCES battle (id) ON DELETE SET NULL;

CREATE INDEX location_battle ON location (battle) WHERE battle IS NOT NULL;
