-- Loading each source's history, one season at a time.
--
-- A backfill can take hours (Natural Stat Trick asks for four minutes between
-- pages), so every season is its own job: a run that stops part way picks up at
-- the first season not done. The data itself is written by ordinary ingest runs;
-- these rows only track the work.

CREATE TABLE backfill_jobs (
    source_id    text NOT NULL REFERENCES sources,
    season       season_year NOT NULL,
    status       text NOT NULL DEFAULT 'pending'
                 CHECK (status IN ('pending', 'running', 'done', 'failed')),
    attempts     smallint NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    started_at   timestamptz,
    finished_at  timestamptz,
    rows_written integer CHECK (rows_written >= 0),
    error        text,
    PRIMARY KEY (source_id, season),
    CHECK ((status = 'pending') = (started_at IS NULL)),
    CHECK ((status = 'running') = (started_at IS NOT NULL AND finished_at IS NULL)),
    CHECK ((status IN ('done', 'failed')) = (finished_at IS NOT NULL)),
    CHECK ((status = 'done') = (rows_written IS NOT NULL)),
    CHECK ((status = 'failed') = (error IS NOT NULL))
);
