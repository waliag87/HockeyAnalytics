-- Accounts, sessions and saved charts. People sign in with Google: an account is
-- identified by Google's stable subject id (`sub`), never by email, which can change.
-- Only the subject, email address, display name and creation time are kept.

CREATE TABLE users (
    -- Identity, never reused after an account is deleted, so a logged id keeps
    -- meaning one person.
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    google_sub  text        NOT NULL UNIQUE CHECK (google_sub <> ''),
    email       text        NOT NULL,
    name        text        NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now()
);

-- A session is the SHA-256 of a random token held in a cookie; the token itself is
-- never stored.
CREATE TABLE sessions (
    token_hash  bytea       PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    user_id     bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at  timestamptz NOT NULL DEFAULT now(),
    expires_at  timestamptz NOT NULL,
    CHECK (expires_at >= created_at)
);
CREATE INDEX sessions_by_user ON sessions (user_id);
CREATE INDEX sessions_by_expiry ON sessions (expires_at);

CREATE TABLE charts (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id     bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind        text        NOT NULL
                CHECK (kind IN ('card', 'compare', 'scatter', 'leaderboard', 'builder')),
    title       text        NOT NULL,
    query       text        NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, kind, query)
);
CREATE INDEX charts_by_user ON charts (user_id, updated_at DESC);

-- Sign-in attempts in flight: one row per visit to Google, keyed by the SHA-256 of
-- its `state`, holding the ID-token nonce, the PKCE verifier and where to return.
-- Each row is used at most once and lives about ten minutes.
CREATE TABLE sign_in_attempts (
    state_hash    bytea       PRIMARY KEY CHECK (octet_length(state_hash) = 32),
    nonce         text        NOT NULL,
    code_verifier text        NOT NULL,
    return_to     text        NOT NULL,
    expires_at    timestamptz NOT NULL
);
CREATE INDEX sign_in_attempts_by_expiry ON sign_in_attempts (expires_at);
