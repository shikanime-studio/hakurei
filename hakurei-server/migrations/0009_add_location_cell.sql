-- The cell of the zone's map a player stands on. No map has a cell -1, and a
-- player on a cell that is not open ground stands at the zone's entrance.
ALTER TABLE location
    ADD COLUMN x INTEGER NOT NULL DEFAULT -1,
    ADD COLUMN y INTEGER NOT NULL DEFAULT -1;
