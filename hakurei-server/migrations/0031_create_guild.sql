-- Guilds: many players under one name. A player is in one at a time, and a
-- guild ends when its last member leaves.
CREATE TABLE guild (
    id      BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name    TEXT NOT NULL,
    founded TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX guild_name ON guild (lower(name));

CREATE TABLE guild_member (
    player BIGINT PRIMARY KEY REFERENCES account (number),
    guild  BIGINT NOT NULL REFERENCES guild (id) ON DELETE CASCADE,
    -- 1 member, 2 officer, 3 leader.
    rank   SMALLINT NOT NULL CHECK (rank BETWEEN 1 AND 3),
    joined TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX guild_member_guild ON guild_member (guild);
CREATE UNIQUE INDEX guild_leader ON guild_member (guild) WHERE rank = 3;

-- Invitations count until the guest answers them.
CREATE TABLE guild_invite (
    guest BIGINT NOT NULL REFERENCES account (number),
    guild BIGINT NOT NULL REFERENCES guild (id) ON DELETE CASCADE,
    host  BIGINT NOT NULL REFERENCES account (number),
    sent  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (guest, guild)
);

CREATE INDEX guild_invite_guild ON guild_invite (guild);
