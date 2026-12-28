-- What players know each other by, instead of the sign-in subject: a number that
-- never changes, and a name they choose. Without a name they are "Traveller 12".
-- The old display name was a piece of the subject.
ALTER TABLE account
    DROP COLUMN display_name,
    ADD COLUMN number BIGINT GENERATED ALWAYS AS IDENTITY UNIQUE,
    ADD COLUMN name TEXT;

-- "Reimu" and "reimu" cannot be two players.
CREATE UNIQUE INDEX account_name ON account (lower(name));
