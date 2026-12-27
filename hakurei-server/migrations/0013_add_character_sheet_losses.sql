-- Recent losses per scenario (scenario name -> count). Enemies get easier in a
-- fight the player keeps losing.
ALTER TABLE character_sheet ADD COLUMN IF NOT EXISTS losses JSONB NOT NULL DEFAULT '{}';
