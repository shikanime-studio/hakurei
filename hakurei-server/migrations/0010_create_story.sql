-- How far each player is in the story: the id of the last step they finished
-- (`hakurei_content::story::STEPS`). No row means they have not begun.
CREATE TABLE story (
    subject  TEXT PRIMARY KEY,
    finished TEXT NOT NULL,
    updated  TIMESTAMPTZ NOT NULL DEFAULT now()
);
