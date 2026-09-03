-- #216: persist the per-scenario repeat counters (anti-farm decay state).
-- Without this, a restart resets the diminishing-grant counters and farm
-- routes reopen. JSONB map: scenario name -> play count.
ALTER TABLE character_sheet ADD COLUMN IF NOT EXISTS plays JSONB NOT NULL DEFAULT '{}';
