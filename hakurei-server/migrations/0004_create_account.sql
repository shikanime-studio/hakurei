-- Accounts (#178 slice 1): identity row behind every subject. The JWT
-- subject remains the join key; the account row carries display metadata and
-- anchors character_sheet with a foreign key so a sheet can never outlive
-- its identity.
CREATE TABLE IF NOT EXISTS account (
    subject      TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    created      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- A progression row without an identity row is corrupt state.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'character_sheet_subject_fkey'
    ) THEN
        ALTER TABLE character_sheet
            ADD CONSTRAINT character_sheet_subject_fkey
            FOREIGN KEY (subject) REFERENCES account(subject);
    END IF;
END $$;
