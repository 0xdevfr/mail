CREATE TABLE api_keys (
    id uuid PRIMARY KEY,
    sub text NOT NULL,
    name text NOT NULL,
    prefix text NOT NULL,
    hash bytea NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    revoked_at timestamptz
);

CREATE INDEX api_keys_sub_idx ON api_keys (sub) WHERE revoked_at IS NULL;
