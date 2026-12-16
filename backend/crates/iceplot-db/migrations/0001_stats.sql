-- Hockey statistics, independent of where they came from.
--
-- Design:
--   * Every statistic is stored as a raw count (goals, shot attempts, seconds on
--     ice, expected goals ...). Rates and percentages are derived when read, so
--     any span of games aggregates correctly: sum the counts, then divide.
--   * Each row records its source. Sources are never mixed in one chart, because
--     their expected-goals models and event definitions differ.
--   * Two grains: per game, and per season. A source that publishes game logs has
--     its season rows derived from them; a source that only publishes season
--     totals writes season rows directly. `origin` says which.
--   * Every write belongs to an ingest run, so each number can be traced to when
--     and how it was loaded, and readers can tell when the data changed.

CREATE DOMAIN season_year AS smallint
    CHECK (VALUE BETWEEN 1917 AND 2100);
COMMENT ON DOMAIN season_year IS 'The calendar year a season starts in: 2024 is 2024-25.';

CREATE DOMAIN team_code AS text
    CHECK (VALUE ~ '^[A-Z]{3}$');

CREATE DOMAIN situation AS text
    CHECK (VALUE IN ('all', '5v5', '5v4', '4v5'));

CREATE DOMAIN game_type AS text
    CHECK (VALUE IN ('regular', 'playoffs'));

CREATE DOMAIN skater_position AS text
    CHECK (VALUE IN ('C', 'L', 'R', 'D'));

CREATE DOMAIN stat_origin AS text
    CHECK (VALUE IN ('reported', 'derived'));

-- Counts can never be negative.
CREATE DOMAIN count_small AS smallint CHECK (VALUE >= 0);
CREATE DOMAIN count_int AS integer CHECK (VALUE >= 0);
CREATE DOMAIN amount_real AS real CHECK (VALUE >= 0 AND VALUE <> 'NaN' AND VALUE <> 'Infinity');
CREATE DOMAIN amount AS double precision
    CHECK (VALUE >= 0 AND VALUE <> 'NaN' AND VALUE <> 'Infinity');

CREATE TABLE sources (
    id   text PRIMARY KEY CHECK (id ~ '^[a-z][a-z0-9_]{1,31}$'),
    name text NOT NULL CHECK (name <> ''),
    url  text NOT NULL CHECK (url ~ '^https://'),
    -- When a request does not name a source, the available one with the lowest
    -- rank answers it.
    rank smallint NOT NULL UNIQUE
);

INSERT INTO sources (id, name, url, rank) VALUES
    ('moneypuck', 'MoneyPuck.com', 'https://moneypuck.com/data.htm', 10),
    ('nst', 'Natural Stat Trick', 'https://www.naturalstattrick.com', 20),
    ('nhl', 'NHL.com', 'https://www.nhl.com/standings', 30);

CREATE TABLE ingest_runs (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source_id    text NOT NULL REFERENCES sources,
    -- What was loaded, for people reading the log: "2024 regular season".
    scope        text NOT NULL CHECK (scope <> ''),
    status       text NOT NULL DEFAULT 'running'
                 CHECK (status IN ('running', 'succeeded', 'failed')),
    started_at   timestamptz NOT NULL DEFAULT now(),
    finished_at  timestamptz,
    rows_written integer CHECK (rows_written >= 0),
    error        text,
    CHECK ((status = 'running') = (finished_at IS NULL)),
    CHECK ((status = 'failed') = (error IS NOT NULL))
);
CREATE INDEX ingest_runs_succeeded ON ingest_runs (id) WHERE status = 'succeeded';

CREATE TABLE players (
    -- The NHL's player id. Sources that use their own ids map them in
    -- player_aliases.
    id         integer PRIMARY KEY CHECK (id > 0),
    name       text NOT NULL CHECK (name <> ''),
    -- Name and position as of the latest season loaded for the player, so
    -- loading an old season never overwrites a current name or position.
    position    skater_position NOT NULL,
    last_season season_year NOT NULL,
    birth_date  date,
    shoots      text CHECK (shoots IN ('L', 'R')),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE player_aliases (
    source_id   text NOT NULL REFERENCES sources,
    external_id text NOT NULL CHECK (external_id <> ''),
    player_id   integer NOT NULL REFERENCES players ON DELETE CASCADE,
    PRIMARY KEY (source_id, external_id)
);
CREATE INDEX player_aliases_by_player ON player_aliases (player_id);

-- A team as it was in one season: name, alignment and standings.
CREATE TABLE team_seasons (
    season       season_year NOT NULL,
    team         team_code NOT NULL,
    name         text NOT NULL CHECK (name <> ''),
    conference   text,
    division     text,
    -- Where the name and standings came from; null for the built-in directory.
    source_id    text REFERENCES sources,
    games_played count_small,
    wins         count_small,
    losses       count_small,
    ot_losses    count_small,
    points       count_small,
    PRIMARY KEY (season, team),
    -- Standings are known completely or not at all.
    CHECK (num_nulls(games_played, wins, losses, ot_losses, points) IN (0, 5))
);

CREATE TABLE games (
    id         integer PRIMARY KEY CHECK (id > 0),  -- NHL game id, e.g. 2024020001
    season     season_year NOT NULL,
    game_type  game_type NOT NULL,
    date       date NOT NULL,
    home_team  team_code NOT NULL,
    away_team  team_code NOT NULL,
    home_goals count_small,
    away_goals count_small,
    decided_in text CHECK (decided_in IN ('regulation', 'overtime', 'shootout')),
    CHECK (home_team <> away_team),
    CHECK (num_nulls(home_goals, away_goals) IN (0, 2)),
    FOREIGN KEY (season, home_team) REFERENCES team_seasons,
    FOREIGN KEY (season, away_team) REFERENCES team_seasons,
    -- Lets stats rows copy these columns for fast range scans while staying
    -- consistent with the game they belong to.
    UNIQUE (id, season, game_type, date)
);
CREATE INDEX games_by_date ON games (season, game_type, date);

-- One skater's counts in one game, in one situation.
CREATE TABLE skater_game_stats (
    source_id         text NOT NULL REFERENCES sources,
    game_id           integer NOT NULL,
    season            season_year NOT NULL,
    game_type         game_type NOT NULL,
    game_date         date NOT NULL,
    situation         situation NOT NULL,
    player_id         integer NOT NULL REFERENCES players,
    team              team_code NOT NULL,
    position          skater_position NOT NULL,
    ingest_run_id     bigint NOT NULL REFERENCES ingest_runs,

    toi_seconds       amount_real NOT NULL,
    goals             count_small NOT NULL,
    primary_assists   count_small NOT NULL,
    secondary_assists count_small NOT NULL,
    shots_on_goal     count_small NOT NULL,
    shot_attempts     count_small NOT NULL,
    ixg               amount_real NOT NULL,
    hits              count_small NOT NULL,
    takeaways         count_small NOT NULL,
    giveaways         count_small NOT NULL,
    blocks            count_small NOT NULL,
    penalties_taken   count_small NOT NULL,
    penalties_drawn   count_small NOT NULL,
    faceoffs_won      count_small NOT NULL,
    faceoffs_lost     count_small NOT NULL,
    cf                count_small NOT NULL,
    ca                count_small NOT NULL,
    sf                count_small NOT NULL,
    sa                count_small NOT NULL,
    gf                count_small NOT NULL,
    ga                count_small NOT NULL,
    xgf               amount_real NOT NULL,
    xga               amount_real NOT NULL,
    hdcf              count_small NOT NULL,
    hdca              count_small NOT NULL,
    oz_starts         count_small NOT NULL,
    dz_starts         count_small NOT NULL,
    -- Team events while the skater was on the bench; not every source has them.
    off_cf            count_small,
    off_ca            count_small,
    off_xgf           amount_real,
    off_xga           amount_real,

    PRIMARY KEY (source_id, game_id, situation, player_id),
    FOREIGN KEY (game_id, season, game_type, game_date)
        REFERENCES games (id, season, game_type, date) ON UPDATE CASCADE,
    FOREIGN KEY (season, team) REFERENCES team_seasons,
    CHECK (num_nulls(off_cf, off_ca, off_xgf, off_xga) IN (0, 4))
);
-- Date-range aggregation for a league table, and one player's game log.
CREATE INDEX skater_game_stats_by_date
    ON skater_game_stats (source_id, season, game_type, situation, game_date);
CREATE INDEX skater_game_stats_by_player ON skater_game_stats (player_id, game_date);

-- One skater's totals for a season, in one situation.
CREATE TABLE skater_season_stats (
    source_id         text NOT NULL REFERENCES sources,
    season            season_year NOT NULL,
    game_type         game_type NOT NULL,
    situation         situation NOT NULL,
    player_id         integer NOT NULL REFERENCES players,
    -- The last team the skater played for that season, and their listed position.
    team              team_code NOT NULL,
    position          skater_position NOT NULL,
    origin            stat_origin NOT NULL,
    ingest_run_id     bigint NOT NULL REFERENCES ingest_runs,

    games_played      count_small NOT NULL,
    toi_seconds       amount NOT NULL,
    goals             count_int NOT NULL,
    primary_assists   count_int NOT NULL,
    secondary_assists count_int NOT NULL,
    shots_on_goal     count_int NOT NULL,
    shot_attempts     count_int NOT NULL,
    ixg               amount NOT NULL,
    hits              count_int NOT NULL,
    takeaways         count_int NOT NULL,
    giveaways         count_int NOT NULL,
    blocks            count_int NOT NULL,
    penalties_taken   count_int NOT NULL,
    penalties_drawn   count_int NOT NULL,
    faceoffs_won      count_int NOT NULL,
    faceoffs_lost     count_int NOT NULL,
    cf                count_int NOT NULL,
    ca                count_int NOT NULL,
    sf                count_int NOT NULL,
    sa                count_int NOT NULL,
    gf                count_int NOT NULL,
    ga                count_int NOT NULL,
    xgf               amount NOT NULL,
    xga               amount NOT NULL,
    hdcf              count_int NOT NULL,
    hdca              count_int NOT NULL,
    oz_starts         count_int NOT NULL,
    dz_starts         count_int NOT NULL,
    off_cf            count_int,
    off_ca            count_int,
    off_xgf           amount,
    off_xga           amount,

    PRIMARY KEY (source_id, season, game_type, situation, player_id),
    FOREIGN KEY (season, team) REFERENCES team_seasons,
    CHECK (num_nulls(off_cf, off_ca, off_xgf, off_xga) IN (0, 4))
);
CREATE INDEX skater_season_stats_by_player ON skater_season_stats (player_id, season);

-- One team's counts in one game, in one situation.
CREATE TABLE team_game_stats (
    source_id     text NOT NULL REFERENCES sources,
    game_id       integer NOT NULL,
    season        season_year NOT NULL,
    game_type     game_type NOT NULL,
    game_date     date NOT NULL,
    situation     situation NOT NULL,
    team          team_code NOT NULL,
    ingest_run_id bigint NOT NULL REFERENCES ingest_runs,

    toi_seconds   amount_real NOT NULL,
    gf            count_small NOT NULL,
    ga            count_small NOT NULL,
    xgf           amount_real NOT NULL,
    xga           amount_real NOT NULL,
    cf            count_small NOT NULL,
    ca            count_small NOT NULL,
    sf            count_small NOT NULL,
    sa            count_small NOT NULL,
    hdcf          count_small NOT NULL,
    hdca          count_small NOT NULL,

    PRIMARY KEY (source_id, game_id, situation, team),
    FOREIGN KEY (game_id, season, game_type, game_date)
        REFERENCES games (id, season, game_type, date) ON UPDATE CASCADE,
    FOREIGN KEY (season, team) REFERENCES team_seasons
);
CREATE INDEX team_game_stats_by_date
    ON team_game_stats (source_id, season, game_type, situation, game_date);

-- One team's totals for a season, in one situation.
CREATE TABLE team_season_stats (
    source_id     text NOT NULL REFERENCES sources,
    season        season_year NOT NULL,
    game_type     game_type NOT NULL,
    situation     situation NOT NULL,
    team          team_code NOT NULL,
    origin        stat_origin NOT NULL,
    ingest_run_id bigint NOT NULL REFERENCES ingest_runs,

    games_played  count_small NOT NULL,
    toi_seconds   amount NOT NULL,
    gf            count_int NOT NULL,
    ga            count_int NOT NULL,
    xgf           amount NOT NULL,
    xga           amount NOT NULL,
    cf            count_int NOT NULL,
    ca            count_int NOT NULL,
    sf            count_int NOT NULL,
    sa            count_int NOT NULL,
    hdcf          count_int NOT NULL,
    hdca          count_int NOT NULL,

    PRIMARY KEY (source_id, season, game_type, situation, team),
    FOREIGN KEY (season, team) REFERENCES team_seasons
);

-- What each source has loaded, per season: answered without scanning the stats.
CREATE TABLE coverage (
    source_id       text NOT NULL REFERENCES sources,
    season          season_year NOT NULL,
    game_type       game_type NOT NULL,
    -- 'game' when season rows are derived from game logs, 'season' when the
    -- source published season totals only.
    grain           text NOT NULL CHECK (grain IN ('game', 'season')),
    situations      text[] NOT NULL CHECK (cardinality(situations) > 0),
    skater_rows     count_int NOT NULL,
    team_rows       count_int NOT NULL,
    first_game_date date,
    last_game_date  date,
    ingest_run_id   bigint NOT NULL REFERENCES ingest_runs,
    updated_at      timestamptz NOT NULL,
    PRIMARY KEY (source_id, season, game_type),
    CHECK ((grain = 'game') = (first_game_date IS NOT NULL)),
    CHECK (num_nulls(first_game_date, last_game_date) IN (0, 2)),
    CHECK (first_game_date <= last_game_date)
);
