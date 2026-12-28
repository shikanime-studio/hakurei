-- Groups of players. A group exists while it has at least two members, and a
-- player is in one at a time.
CREATE TABLE party (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY
);

CREATE TABLE party_member (
    player BIGINT PRIMARY KEY REFERENCES account (number),
    party  BIGINT NOT NULL REFERENCES party (id) ON DELETE CASCADE,
    joined TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX party_member_party ON party_member (party);

-- Invitations that nobody has answered. They count for a minute.
CREATE TABLE party_invite (
    host  BIGINT NOT NULL REFERENCES account (number),
    guest BIGINT NOT NULL REFERENCES account (number),
    sent  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (guest, host)
);
