# Iceplot

Iceplot is a studio for making public-data hockey charts, in the style made popular by
public hockey analysts. The **chart builder** (`/make`) draws scatter plots, ranked bars,
beeswarms, season-by-season trends and percentile grids from any skater or team metric,
or from your own formula that combines two metrics. Start from a template, then change
the chart type, metrics, filters, highlighted players, colours, canvas size and text.
Percentile player cards and side-by-side player comparisons have their own pages.

Every chart downloads as a PNG (at a fixed social, phone or article size), an SVG or a
CSV, comes with an accessible data table, and is fully described by its URL, so a copied
link reproduces it exactly.
With a free account (a username and a password, no email), charts can be saved to
**My charts** and reopened later.

- **Back end:** Rust (axum) and PostgreSQL. It collects data from public sources into
  the database, computes rates, shares and percentiles, and serves a JSON API and the
  built front end.
- **Front end:** React 19 and TypeScript, with hand-drawn SVG charts (d3 for scales only).

## Quick start

Requirements: Rust 1.85+, Node 22+ and PostgreSQL 14+ (Docker Compose provides one).

```sh
# 0. Start PostgreSQL and point the server at it
docker compose up -d db
export DATABASE_URL=postgres://iceplot:iceplot@127.0.0.1:5432/iceplot

# 1. Build the server and fetch data into the database
cd backend
cargo build --release
./target/release/iceplot ingest --season 2024 --season 2025 --cache-dir ../.cache/http

# 2. Build the front end
cd ../frontend
npm ci
npm run build

# 3. Serve both on http://127.0.0.1:8080
cd ..
backend/target/release/iceplot serve --static-dir frontend/dist
```

Every command creates or updates the database schema itself (`iceplot migrate` does only
that, for deploy pipelines). Snapshot files written by earlier versions load with
`iceplot import data/` (the source is read from each file).

The server keeps accounts in `data/accounts.sqlite3` (see `--db`). Its session cookie
is `Secure`; browsers accept that on `http://localhost` and `http://127.0.0.1`, but if
yours drops it over plain HTTP during development, add `--insecure-cookies`.

For front-end development, run `iceplot serve` on its own and `npm run dev` in
`frontend/`; Vite proxies `/api` to `http://127.0.0.1:8080` (override with `ICEPLOT_API`).

With Docker: `docker compose up -d` runs PostgreSQL and the app on
`http://127.0.0.1:8080`; load a season once with
`docker compose exec app iceplot ingest --season 2025`.

### Server options

| Flag | Environment | Default | Purpose |
| --- | --- | --- | --- |
| `--database-url` | `DATABASE_URL` | `postgres://iceplot:iceplot@127.0.0.1:5432/iceplot` | Statistics database (every command) |
| `--database-pool` | `ICEPLOT_DATABASE_POOL` | `16` | Most database connections to hold open |
| `--addr` | `ICEPLOT_ADDR` | `127.0.0.1:8080` | Listen address |
| `--static-dir` | `ICEPLOT_STATIC_DIR` | none | Built front end to serve |
| `--refresh-hours` | `ICEPLOT_REFRESH_HOURS` | off | Re-ingest the source's newest loaded season every N hours |
| `--source` | `ICEPLOT_SOURCE` | `moneypuck` | `moneypuck` or `nst` (see below) |
| `--cache-dir` | `ICEPLOT_CACHE_DIR` | none | Cache raw downloads |
| `--db` | `ICEPLOT_DB` | `data/accounts.sqlite3` | Accounts and saved charts (SQLite) |
| `--insecure-cookies` | `ICEPLOT_INSECURE_COOKIES` | off | Send the session cookie over plain HTTP. Development only |
| `--trust-forwarded-for` | `ICEPLOT_TRUST_FORWARDED_FOR` | off | Rate-limit by the last `X-Forwarded-For` entry. Set only behind a reverse proxy |
| `--client-attempts` | `ICEPLOT_CLIENT_ATTEMPTS` | `30` | Sign-in and sign-up attempts per client address per 15 minutes |

Logging follows `RUST_LOG` (for example `RUST_LOG=iceplot=debug`).

## Data sources

| Source | Used for |
| --- | --- |
| [MoneyPuck](https://moneypuck.com/data.htm) season summaries | Skater and team statistics, including expected goals (the default source) |
| NHL public statistics API (`api-web.nhle.com`) | Standings, team names, and players' full names with accents (MoneyPuck's files strip them) |
| [Natural Stat Trick](https://www.naturalstattrick.com/) | Skater (individual and on-ice) and team tables for every game state, read from pages you save in your browser (below). |

### Natural Stat Trick

Natural Stat Trick answers automated requests with a Cloudflare challenge (HTTP 403),
and its `robots.txt` asks every crawler to wait 240 seconds between requests and shuts
some crawlers out entirely. Iceplot respects that: it does not try to get around the
challenge. Instead, it reads NST pages that you open and save yourself:

```sh
# 1. List the 12 pages a season needs, and the file name to save each one under
iceplot nst-pages --season 2024

# 2. Open each URL in your browser and save it ("Web page, HTML only") into one folder

# 3. Build the season from those files; NST itself is never contacted
iceplot ingest --season 2024 --nst-pages ~/Downloads/nst-2024
```

Standings and team names still come from the NHL API. `iceplot ingest --source nst`
also still works where NST allows it, at one request every 240 seconds as `robots.txt`
asks (about 48 minutes a season); a refusal stops the ingest with a clear error rather
than writing partial data.

Charts credit exactly the sources a season was built from. Season snapshots are
generated locally and are **not** committed to this repository; respect each source's
terms before redistributing them.

**Politeness.** The HTTP client identifies itself in its User-Agent, waits at least
2 seconds between requests to a host (240 seconds for Natural Stat Trick, as its
`robots.txt` asks), retries
`429` and `5xx` responses with back-off that honours `Retry-After`, treats `401`/`403`
as "blocked" rather than retrying, and can cache every download on disk.

## How the numbers work

- **Rates and shares.** Per-60 rates are `count / minutes × 60`. Shares are
  `for / (for + against)` while the skater is on the ice; relative shares subtract the
  team's share while the skater is on the bench.
- **Percentiles** rank a skater against their position group (forwards or defenders),
  league-wide, among skaters above an ice-time minimum for the chosen game state. Ties use
  the mid-rank method. Metrics where lower is better are flipped, so a high percentile is
  always good; neutral context metrics (games played, zone starts) are drawn in grey.
  Filtering to one team never changes anyone's percentile.
- **Ice-time minimum.** The suggested minimum is a quarter of the season's highest ice
  time in that game state, rounded to 10 minutes, so it grows through the season.

The in-app Methodology page includes a generated glossary of all 39 skater and 19 team
metrics.

## The chart builder

| Chart | Shows | Extras |
| --- | --- | --- |
| Scatter | Two metrics against each other | Size by a metric, colour by position or by a metric's percentile, line of best fit, median lines |
| Ranked bars | The top or bottom 10 to 50 in one metric | Values or percentiles; picks outside the cut keep their true rank |
| Beeswarm | Where everyone sits in one metric | Forwards and defence on separate rows |
| Trend | One metric across every loaded season | Up to four lines; with none picked, the latest leaders |
| Grid | Percentiles across up to 12 metrics | Pick the rows, or take the top N |

Any metric slot also takes a formula, written `op:a:b` in the URL (`div`, `sub`, `add`,
`mul`), for example `metric=sub:goals_per60:ixg_per60` for finishing above expected. The
first four highlighted players or teams get their own colours from a colour-vision-safe
palette; everyone else stays in the background. Charts are laid out on a fixed artboard
(16:9, 4:5, square, article width or fit screen) and export at twice that size. What
the preview shows is what downloads: on a fixed artboard, bars and grid rows shrink to fit
and the builder says when some did not. Wide artboards use a compact header. When every
value sits far from zero, ranked bars become a dot plot on a trimmed axis. The background
follows the site theme unless you pick light or dark. On phones the settings open as a
sheet from the "Edit chart" button. Links to
the retired `/studio/scatter` and `/studio/leaderboard` pages redirect to the matching
builder chart.

## Accounts and saved charts

A saved chart is its page and its URL query string, so it reopens exactly as it was
saved. Saving the same settings again renames the existing entry instead of adding a
duplicate. An account holds up to 500 charts.

- **Passwords** are hashed with Argon2id at OWASP's recommended cost (19 MiB, 2 passes),
  must be 8 to 256 characters and may not equal the username. Signing in with an unknown
  username takes as long as with a wrong password, so responses do not reveal which
  usernames exist.
- **Sessions** are random 256-bit tokens in a `__Host-` cookie that is `HttpOnly`,
  `Secure` and `SameSite=Lax`, valid for 30 days. The database stores only their
  SHA-256. Changing the password signs out every other session.
- **Cross-site requests.** Writes that a browser labels as cross-site (by
  `Sec-Fetch-Site`, or an `Origin` that does not match `Host`) are refused with `403`.
  Account routes send no CORS headers, accept only JSON bodies of at most 16 KiB, and
  are never cached (`Cache-Control: no-store`).
- **Rate limits.** 30 sign-in or sign-up attempts per client address and 10 sign-in
  attempts per username in each 15 minutes; past that, `429` with `Retry-After`.
- **Privacy.** Another account's chart behaves exactly like one that does not exist
  (`404`). Deleting an account deletes its sessions and charts.

There is no email address, so there is no password reset: an account whose password is
forgotten cannot be recovered.

## Storage

Statistics live in PostgreSQL (`backend/crates/iceplot-db`), as raw counts so every rate
and percentile is computed the same way whatever the source:

- **Two grains.** Season totals, and game logs (one row per player, game and game
  state). When a source has game logs, its season totals are rolled up from them in the
  same transaction, so the two never disagree, and charts can cover any span of dates.
- **One source per row.** MoneyPuck, Natural Stat Trick and any later source each keep
  their own rows; a chart reads exactly one. Sources are ranked, and the best-ranked
  source with data for a season is the default.
- **Atomic, audited loads.** Each load replaces one source's season (or a batch of
  games) in a single transaction and is recorded in `ingest_runs`; a failed load is
  recorded with its error and changes nothing. The newest successful run is the data
  version: the server caches what it reads by version and checks it every two seconds,
  so new data appears without a restart and `ETag`s change exactly when data does.
- **Coverage.** A `coverage` table records what each source has for each season (grain,
  game states, row counts, first and last game date); the catalogue is built from it.
- **People and teams.** A player's name and position follow their latest season; team
  names and standings come from the NHL when a load includes them and are never erased
  by one that does not.

Migrations are plain SQL in `crates/iceplot-db/migrations`, embedded in the binary and
checksummed, so an edited migration is refused rather than silently skipped. Connections
are unencrypted, so keep PostgreSQL on the same host or a private network.

## API

The data endpoints are `GET`, return JSON, send `ETag` and `Cache-Control` (and answer
`If-None-Match` with `304`), and report errors as `application/problem+json`.

| Endpoint | Parameters |
| --- | --- |
| `/api/health` | none (`503` while the database is unreachable) |
| `/api/v1/catalog` | none: seasons, game states, metric definitions, teams |
| `/api/v1/skaters` | `season`, `situation` (`5v5`, `all`, `5v4`, `4v5`), `metrics` (comma list, at most 16), `position` (`all`, `F`, `D`, `C`, `L`, `R`), `teams`, `min_toi`, `sort`, `order`, `limit` (at most 2000) |
| `/api/v1/skaters/cards` | `season`, `situation`, `ids` (1–4 player ids), `metrics`, `min_toi` |
| `/api/v1/skaters/search` | `season`, `q`, `limit` |
| `/api/v1/teams` | `season`, `situation`, `metrics` |

Every data endpoint also takes `source` (`moneypuck`, `nst`; the best-ranked source with
data by default), `game_type` (`regular`, the default, or `playoffs`) and, for sources
with game logs, `from` and `to` (`YYYY-MM-DD`) to cover only games in that span. The
catalogue lists each season's sources and their first and last game dates.

Account endpoints use the session cookie and JSON bodies:

| Endpoint | Purpose |
| --- | --- |
| `POST /api/v1/auth/register` | `{username, password}`: create an account and sign in (`201`) |
| `POST /api/v1/auth/login` | `{username, password}`: sign in |
| `POST /api/v1/auth/logout` | Sign out (`204`) |
| `GET /api/v1/auth/me` | The signed-in account, or `401` |
| `PUT /api/v1/auth/password` | `{currentPassword, newPassword}` (`204`) |
| `DELETE /api/v1/auth/me` | `{password}`: delete the account and its charts (`204`) |
| `GET /api/v1/charts` | `{charts: [...]}`, most recently saved first |
| `POST /api/v1/charts` | `{kind, title, query}`: `201` when new, `200` when those settings were already saved |
| `PATCH /api/v1/charts/{id}` | `{title}`: rename |
| `DELETE /api/v1/charts/{id}` | Delete (`204`) |

## Accessibility

The studio targets WCAG 2.2 AA:

- Every chart is an SVG with a title and a written summary of its main finding, plus a
  semantic data table (caption, column and row headers) one button away.
- Every builder chart can be explored with arrow keys, Home and End; each mark is
  announced in a live region, and Enter highlights it. The Chart and Data views are ARIA
  tabs, and the download choices are a disclosure that Escape closes.
- Compared players differ by marker shape as well as colour, and charts use direct labels,
  so no information depends on colour alone. The palettes were checked for colour-vision
  deficiencies, and text and control contrast is asserted in unit tests.
- Native form controls throughout; the player search follows the ARIA 1.2 combobox
  pattern. Skip link, visible focus, focus moved to the page on navigation, 44 px targets,
  reflow down to 320 px, reduced-motion and forced-colours support, and light and dark
  themes.
- Sign-in and account forms use visible labels, `autocomplete` hints for password
  managers, a "Show password" toggle, errors linked to their fields, and a summary that
  takes focus when a request fails. Renaming and deleting saved charts happen in place,
  with focus returned to a sensible control afterwards.
- axe runs in the component tests and again in Playwright against every page in both
  themes, with colour contrast included.

## Development

```sh
# Back end
cd backend
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings   # pedantic lints, no unsafe, no unwrap outside tests
# Database tests make their own databases on a PostgreSQL server (docker compose up -d db)
export ICEPLOT_TEST_DATABASE_URL=postgres://iceplot:iceplot@127.0.0.1:5432/postgres
cargo test                                  # unit, property, storage and HTTP integration tests

# Front end
cd frontend
npm run lint          # ESLint: strict type-checked rules, jsx-a11y strict, React hooks
npm run typecheck     # strict TypeScript, including exactOptionalPropertyTypes
npm run test:coverage # Vitest + Testing Library + MSW + axe
npm run build

# End to end: the release server, the built front end and the database in DATABASE_URL
npm run e2e
```

`npm run e2e` starts `../backend/target/release/iceplot` itself (override with
`ICEPLOT_BIN`, `E2E_PORT` and `E2E_DB`), with a fresh accounts database
in the system temporary folder for each run. CI (`.github/workflows/ci.yml`) runs all of
the above against a PostgreSQL service, ingesting one season with a weekly download
cache, and checks that the Docker
image builds.

### Layout

```
backend/
  crates/iceplot-core      domain types, metric definitions, percentiles, queries (no I/O)
  crates/iceplot-sources   polite HTTP client; MoneyPuck, NHL and Natural Stat Trick readers; saved-page import
  crates/iceplot-db        PostgreSQL schema, migrations, atomic loads and snapshot reads
  crates/iceplot-server    axum API, statistics cache, accounts (SQLite), ingest and refresh, the `iceplot` CLI
frontend/
  src/api                  typed API client and TanStack Query hooks
  src/builder              chart builder: URL spec, formulas, chart models, the five chart types
  src/charts               shared SVG chart parts, card and compare charts, text alternatives
  src/components           layout, form controls, chart frame (export, share, data table)
  src/pages                home, chart builder and templates, card and compare, methodology, sign-in, My charts, account
  src/lib                  URL state, formatting, colour and export helpers
  tests/e2e                Playwright tests against the real server
```

Iceplot is not affiliated with the NHL, its teams or any data provider.
