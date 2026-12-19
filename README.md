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
People who sign in with their Google account can save charts to **My charts** and
reopen them later. Iceplot has no passwords of its own.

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

Accounts and saved charts live in the same database. Signing in needs a
Google OAuth client (see [Sign in with Google](#sign-in-with-google)); without one the
site works as before, minus saving charts. Its cookies are `Secure`; browsers accept
that on `http://localhost` and `http://127.0.0.1`, but if yours drops them over plain
HTTP during development, add `--insecure-cookies`.

For front-end development, run `iceplot serve` on its own and `npm run dev` in
`frontend/`; Vite proxies `/api` to `http://127.0.0.1:8080` (override with `ICEPLOT_API`).

With Docker: `docker compose up -d` runs PostgreSQL and the app on
`http://127.0.0.1:8080`; load a season once with
`docker compose exec app iceplot ingest --season 2025`.

### Server options

| Flag | Environment | Default | Purpose |
| --- | --- | --- | --- |
| `--database-url` | `DATABASE_URL` | `postgres://iceplot:iceplot@127.0.0.1:5432/iceplot` | Statistics and accounts (every command) |
| `--database-pool` | `ICEPLOT_DATABASE_POOL` | `16` | Most database connections to hold open |
| `--addr` | `ICEPLOT_ADDR` | `127.0.0.1:8080` | Listen address |
| `--static-dir` | `ICEPLOT_STATIC_DIR` | none | Built front end to serve |
| `--refresh-hours` | `ICEPLOT_REFRESH_HOURS` | off | Re-ingest the source's newest loaded season every N hours |
| `--source` | `ICEPLOT_SOURCE` | `moneypuck` | `moneypuck` or `nst` (see below) |
| `--cache-dir` | `ICEPLOT_CACHE_DIR` | none | Cache raw downloads |
| `--google-client-id` | `ICEPLOT_GOOGLE_CLIENT_ID` | none | Google OAuth client id. Sign-in is off until this, the secret and the public URL are set |
| `--google-client-secret` | `ICEPLOT_GOOGLE_CLIENT_SECRET` | none | Google OAuth client secret (prefer the environment variable) |
| `--public-url` | `ICEPLOT_PUBLIC_URL` | none | Where people reach the site, e.g. `https://iceplot.example`; Google returns them to `<public URL>/api/v1/auth/google/callback` |
| `--insecure-cookies` | `ICEPLOT_INSECURE_COOKIES` | off | Send the session and sign-in cookies over plain HTTP. Development only |
| `--trust-forwarded-for` | `ICEPLOT_TRUST_FORWARDED_FOR` | off | Rate-limit by the last `X-Forwarded-For` entry. Set only behind a reverse proxy |
| `--client-attempts` | `ICEPLOT_CLIENT_ATTEMPTS` | `30` | Sign-in attempts (trips to Google) per client address per 15 minutes |

Boolean options take `true` or `false` in the environment (for example
`ICEPLOT_INSECURE_COOKIES=true`).

Logging follows `RUST_LOG` (for example `RUST_LOG=iceplot=debug`).

## Data sources

| Source | Used for |
| --- | --- |
| [MoneyPuck](https://moneypuck.com/data.htm) season summaries and game logs | Skater and team statistics, including expected goals (the default source). Game logs come from the files listed on that page: the team file on `moneypuck.com` and the per-season skater zips it links to on `peter-tanner.com` |
| NHL public statistics API (`api-web.nhle.com`) | Standings, team names, final scores (and whether a game went to overtime or a shootout), and players' full names with accents (MoneyPuck's files strip them) |
| [Natural Stat Trick](https://www.naturalstattrick.com/) | Skater (individual and on-ice) and team tables for every game state, read from pages you save in your browser (below). |

MoneyPuck's data is free for **non-commercial** use, with credit to MoneyPuck.com
(charts show it). Running Iceplot commercially, or downloading anything not listed on
its data page, needs MoneyPuck's permission first.

### Backfill history

`iceplot backfill` loads several seasons from every source and can be stopped and
started again: each source and season is a job in the `backfill_jobs` table, and a
re-run skips jobs that are done and retries the rest, newest season first.

```sh
# The current season and the five before it, from MoneyPuck and Natural Stat Trick
iceplot backfill --cache-dir ../.cache/http

# Only some seasons or sources; --again reloads seasons that are already done
iceplot backfill --sources moneypuck --from 2021 --to 2025
iceplot backfill --sources moneypuck --from 2025 --to 2025 --again

# Where it stands: waiting, running, done (with rows written) or failed (with the error)
iceplot backfill --status
```

| Flag | Default | Purpose |
| --- | --- | --- |
| `--from` | five seasons before `--to` | First season, by starting year (`2021` is 2021–22) |
| `--to` | the current season | Last season |
| `--sources` | `moneypuck,nst` | Comma separated; sources run side by side, so a slow one does not hold up the other |
| `--again` | off | Reload seasons that are already done |
| `--status` | off | Print the job table and exit |
| `--cache-dir` | none (`ICEPLOT_CACHE_DIR`) | Keep raw downloads so a re-run does not fetch them again |

The command exits non-zero if any season failed; run it again to retry just those.

- **MoneyPuck** loads every regular-season game with each skater's and team's counts
  in every game state, then derives season totals from them, so charts can cover any
  span of dates. Each game gets its final score from the NHL. A season takes about two
  minutes and 450 MB of memory (one skater file unzips to about 170 MB of CSV). Derived
  totals match MoneyPuck's own season files exactly. MoneyPuck's season downloads
  hold no playoff skater lines, so playoff games are skipped with a warning.
- **Natural Stat Trick** loads season totals (12 pages a season) at one request every
  240 seconds, as its `robots.txt` asks: about 48 minutes a season, five hours for six.
  Run it on your own computer or server and leave it going; it obeys NST's
  `robots.txt`, and if NST refuses (it often answers automated requests with a
  Cloudflare challenge, below) that season fails with a clear error and writes
  nothing. Where that happens, build the seasons from saved pages instead.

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

**Politeness.** The HTTP client identifies itself in its User-Agent as `iceplot`,
reads each host's `robots.txt` and never requests a path it disallows, waits at least
2 seconds between requests to a host (or the `Crawl-delay` the site asks for: 240
seconds for Natural Stat Trick), retries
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

## Sign in with Google

Accounts come from Google: Iceplot stores no passwords and has no sign-up form. To turn
sign-in on, create an OAuth client and give the server its id and secret.

1. In [Google Cloud Console](https://console.cloud.google.com/), pick or create a
   project, then open **APIs & Services → OAuth consent screen** (now called **Google
   Auth Platform**). Set it up as an **External** app with the app name, a support
   email and the site's domain. Iceplot only asks for the `openid`, `email` and
   `profile` scopes, which need no verification by Google.
2. Under **Credentials** (or **Clients**), choose **Create credentials → OAuth client
   ID**, with application type **Web application**.
3. Add these **Authorized redirect URIs**:
   - `https://<your domain>/api/v1/auth/google/callback` for the live site;
   - `http://localhost:8080/api/v1/auth/google/callback` for development.

   No JavaScript origins are needed: the browser never talks to Google's APIs directly.
4. Start the server with the client's details. The public URL must match the redirect
   URI registered above, scheme and port included:

   ```sh
   export ICEPLOT_GOOGLE_CLIENT_ID=1234-abc.apps.googleusercontent.com
   export ICEPLOT_GOOGLE_CLIENT_SECRET=...        # keep it out of shell history and git
   export ICEPLOT_PUBLIC_URL=https://iceplot.example
   iceplot serve
   ```

   For local development use `ICEPLOT_PUBLIC_URL=http://localhost:8080` and open the
   site at `http://localhost:8080` (not 127.0.0.1, so it matches the registered URI).
   With `npm run dev`, which forwards `/api` to the server, use
   `http://localhost:5173` as the public URL and register that callback as well.

If none of the three is set, the server starts with sign-in switched off: the two
sign-in endpoints answer `503` (browsers are sent to the sign-in page, which says sign-in
is unavailable) and everything else works. If only some are set, the server refuses to
start.

**What Iceplot stores about a person:** Google's account id for them (the OpenID
Connect `sub`), their email address and their display name as Google reports them
(refreshed at each sign-in), and when the account was created. Accounts are matched on
the Google id only, so a changed email address still finds the same account. Iceplot
never receives a Google password and keeps no Google access or refresh tokens. Deleting
the account from the Account page removes all of it, with the saved charts.

**How it works.** The server is a confidential OpenID Connect client using the
authorization-code flow with PKCE (`S256`):

1. `GET /api/v1/auth/google/start?return_to=/path` creates a random `state`, `nonce`
   and PKCE verifier, stores them (with the return path) in the database for ten
   minutes under a hash of `state`, sets a ten-minute `__Host-` cookie holding `state`,
   and redirects to Google with `scope=openid email profile` and
   `prompt=select_account`.
2. Google redirects back to `GET /api/v1/auth/google/callback?code&state`. The `state`
   must match the browser's cookie, and is consumed so it works once. The server
   exchanges the code (with the verifier and client secret), checks the ID token's RS256
   signature against Google's published keys (cached, and fetched again when a token
   names an unknown key), its issuer, audience, expiry, nonce and `email_verified`, then
   starts a session and redirects to `return_to`.
3. `return_to` must be a path on this site (one leading `/`, not `//` or `/\`);
   anything else becomes `/`. Failures redirect to
   `/sign-in?error=cancelled|failed|unavailable|limited`, never to a raw error page.

## Accounts and saved charts

A saved chart is its page and its URL query string, so it reopens exactly as it was
saved. Saving the same settings again renames the existing entry instead of adding a
duplicate. An account holds up to 500 charts.

- **Sessions** are random 256-bit tokens in a `__Host-` cookie that is `HttpOnly`,
  `Secure` and `SameSite=Lax`, valid for 30 days. The database stores only their
  SHA-256.
- **Cross-site requests.** Writes that a browser labels as cross-site (by
  `Sec-Fetch-Site`, or an `Origin` that does not match `Host`) are refused with `403`.
  (The sign-in `GET`s pass, because Google's redirect back is cross-site; the
  one-time `state` bound to the browser protects them instead.) Account routes send no
  CORS headers, accept only JSON bodies of at most 16 KiB, and are never cached
  (`Cache-Control: no-store`).
- **Rate limits.** 30 sign-in attempts per client address in each 15 minutes; past
  that, the sign-in page explains the wait (`429` with `Retry-After` for API clients).
- **Privacy.** Another account's chart behaves exactly like one that does not exist
  (`404`). Deleting an account deletes its sessions and charts.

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
| `GET /api/v1/auth/google/start` | `return_to`: a browser navigation that redirects to Google (`302`) |
| `GET /api/v1/auth/google/callback` | Where Google sends the browser back; signs in and redirects to `return_to` (`302`) |
| `POST /api/v1/auth/logout` | Sign out (`204`) |
| `GET /api/v1/auth/me` | The signed-in account, `{id, name, email}`, or `401` |
| `DELETE /api/v1/auth/me` | Delete the account and its charts (`204`) |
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
- Forms use visible labels, errors linked to their fields, and a summary that takes
  focus when a request fails; a sign-in that comes back with an error explains it in an
  alert that takes focus. Renaming and deleting saved charts, and deleting the account,
  happen in place, with focus returned to a sensible control afterwards.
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
`ICEPLOT_BIN` and `E2E_PORT`). Each test signs in as a new, unique Google account, so
runs never meet each other's accounts. Sign-in goes through a stand-in for Google
(`tests/e2e/oidc-provider.ts`, on `E2E_OIDC_PORT`, default 4179), which the server is
pointed at with test-only overrides (`ICEPLOT_GOOGLE_AUTH_URL`, `ICEPLOT_GOOGLE_TOKEN_URL`,
`ICEPLOT_GOOGLE_JWKS_URL` and `ICEPLOT_GOOGLE_ISSUER`; never set them in production), so
the browser makes the real round trip. CI (`.github/workflows/ci.yml`) runs all of
the above against a PostgreSQL service, ingesting one season with a weekly download cache, and checks that the Docker
image builds.

### Layout

```
backend/
  crates/iceplot-core      domain types, metric definitions, percentiles, queries (no I/O)
  crates/iceplot-sources   polite HTTP client; MoneyPuck, NHL and Natural Stat Trick readers; saved-page import
  crates/iceplot-db        PostgreSQL schema (statistics and accounts), migrations, atomic loads and snapshot reads
  crates/iceplot-server    axum API, statistics cache, Sign in with Google, accounts, ingest and refresh, the `iceplot` CLI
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
