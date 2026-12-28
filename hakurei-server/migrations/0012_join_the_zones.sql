-- x and y are cells of the one land now, not of the zone's own map. Everybody
-- stands at the entrance of their zone after this. `zone` is the region the cell
-- is in.
UPDATE location SET x = -1, y = -1;

-- Players look for others by distance, across the borders of regions.
DROP INDEX location_zone_seen;
CREATE INDEX location_cell ON location (x, y);
