-- #183 slice 1: spell-point build per sheet (kit card index -> points).
ALTER TABLE character_sheet
    ADD COLUMN IF NOT EXISTS spell_points JSONB NOT NULL DEFAULT '{}';
