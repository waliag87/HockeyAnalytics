# Iceplot

Iceplot is a studio for making public-data hockey charts: percentile player cards,
player comparisons, scatter plots and leaderboards, in the style made popular by
public hockey analysts. Every chart downloads as a PNG or SVG, comes with an accessible
data table, and is fully described by its URL, so a copied link reproduces it exactly.

- **Back end:** Rust (axum). It collects season data from public sources, computes
  rates, shares and percentiles, and serves a JSON API and the built front end.
- **Front end:** React 19 and TypeScript, with hand-drawn SVG charts (d3 for scales only).

## Quick start

Requirements: Rust 1.85+ and Node 22+.

```sh
# 1. Build the server and fetch data (one file per season, written to ./data)
cd backend
cargo build --release
./target/release/iceplot ingest --season 2024 --season 2025 --data-dir ../data --cache-dir ../.cache/http

# 2. Build the front end
cd ../frontend
npm ci
npm run build

# 3. Serve both on http://127.0.0.1:8080
cd ..
backend/target/release/iceplot serve --data-dir data --static-dir frontend/dist
```

For front-end development, run `iceplot serve` on its own and `npm run dev` in
`frontend/`; Vite proxies `/api` to `http://127.0.0.1:8080` (override with `ICEPLOT_API`).

With Docker: `docker build -t iceplot .`, then
`docker run -p 8080:8080 -v iceplot-data:/srv/iceplot/data iceplot`, and run
`docker exec <container> iceplot ingest --season 2025` once to load a season.

### Server options

| Flag | Environment | Default | Purpose |
| --- | --- | --- | --- |
| `--addr` | `ICEPLOT_ADDR` | `127.0.0.1:8080` | Listen address |
| `--data-dir` | `ICEPLOT_DATA_DIR` | `data` | Season snapshots (`2024.json`, …) |
| `--static-dir` | `ICEPLOT_STATIC_DIR` | none | Built front end to serve |
| `--refresh-hours` | `ICEPLOT_REFRESH_HOURS` | off | Re-ingest the newest season every N hours |
| `--source` | `ICEPLOT_SOURCE` | `moneypuck` | `moneypuck` or `nst` (see below) |
| `--cache-dir` | `ICEPLOT_CACHE_DIR` | none | Cache raw downloads |

Logging follows `RUST_LOG` (for example `RUST_LOG=iceplot=debug`).

## Data sources

| Source | Used for |
| --- | --- |
| [MoneyPuck](https://moneypuck.com/data.htm) season summaries | Skater and team statistics, including expected goals (the default source) |
| NHL public statistics API (`api-web.nhle.com`) | Standings, team names, and players' full names with accents (MoneyPuck's files strip them) |
| [Natural Stat Trick](https://www.naturalstattrick.com/) | A complete table reader is included (`--source nst`), but the site currently answers automated requests with a Cloudflare challenge (HTTP 403). The scraper is tested against fixtures that mirror its table layout; when it is blocked, ingest stops with a clear error instead of writing partial data. |

Charts credit exactly the sources a season was built from. Season snapshots are
generated locally and are **not** committed to this repository; respect each source's
terms before redistributing them.

**Politeness.** The HTTP client identifies itself in its User-Agent, waits at least
2 seconds between requests to a host (10 seconds for Natural Stat Trick), retries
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

## API

All endpoints are `GET`, return JSON, send `ETag` and `Cache-Control` (and answer
`If-None-Match` with `304`), and report errors as `application/problem+json`.

| Endpoint | Parameters |
| --- | --- |
| `/api/health` | none |
| `/api/v1/catalog` | none: seasons, game states, metric definitions, teams |
| `/api/v1/skaters` | `season`, `situation` (`5v5`, `all`, `5v4`, `4v5`), `metrics` (comma list, at most 16), `position` (`all`, `F`, `D`, `C`, `L`, `R`), `teams`, `min_toi`, `sort`, `order`, `limit` (at most 2000) |
| `/api/v1/skaters/cards` | `season`, `situation`, `ids` (1–4 player ids), `metrics`, `min_toi` |
| `/api/v1/skaters/search` | `season`, `q`, `limit` |
| `/api/v1/teams` | `season`, `situation`, `metrics` |

## Accessibility

The studio targets WCAG 2.2 AA:

- Every chart is an SVG with a title and a written summary of its main finding, plus a
  semantic data table (caption, column and row headers) one button away.
- The scatter plot can be explored with arrow keys, Home and End; each point is announced
  in a live region, and Enter highlights it.
- Compared players differ by marker shape as well as colour, and charts use direct labels,
  so no information depends on colour alone. The palettes were checked for colour-vision
  deficiencies, and text and control contrast is asserted in unit tests.
- Native form controls throughout; the player search follows the ARIA 1.2 combobox
  pattern. Skip link, visible focus, focus moved to the page on navigation, 44 px targets,
  reflow down to 320 px, reduced-motion and forced-colours support, and light and dark
  themes.
- axe runs in the component tests and again in Playwright against every page in both
  themes, with colour contrast included.

## Development

```sh
# Back end
cd backend
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings   # pedantic lints, no unsafe, no unwrap outside tests
cargo test                                  # unit, property and HTTP integration tests

# Front end
cd frontend
npm run lint          # ESLint: strict type-checked rules, jsx-a11y strict, React hooks
npm run typecheck     # strict TypeScript, including exactOptionalPropertyTypes
npm run test:coverage # Vitest + Testing Library + MSW + axe
npm run build

# End to end: the release server, the built front end and the data in ../data
npm run e2e
```

`npm run e2e` starts `../backend/target/release/iceplot` itself (override with
`ICEPLOT_BIN`, `E2E_DATA_DIR` and `E2E_PORT`). CI (`.github/workflows/ci.yml`) runs all of
the above, ingesting one season with a weekly download cache, and checks that the Docker
image builds.

### Layout

```
backend/
  crates/iceplot-core      domain types, metric definitions, percentiles, queries (no I/O)
  crates/iceplot-sources   polite HTTP client and the MoneyPuck, NHL and Natural Stat Trick readers
  crates/iceplot-server    axum API, snapshot store, ingest and refresh, the `iceplot` CLI
frontend/
  src/api                  typed API client and TanStack Query hooks
  src/charts               SVG chart components and their text alternatives
  src/components           layout, form controls, chart frame (export, share, data table)
  src/pages                home, the four studios, methodology
  src/lib                  URL state, formatting, colour and export helpers
  tests/e2e                Playwright tests against the real server
```

Iceplot is not affiliated with the NHL, its teams or any data provider.
