/**
 * Chart state lives in the URL, so every chart is shareable and bookmarkable.
 * Each chart kind has a reader that validates untrusted query parameters against
 * the catalog (falling back to sensible defaults) and a writer that produces a
 * canonical query string. Shared links always pin the season, so a link keeps
 * showing the same chart after a new season is loaded.
 */
import type {
  Catalog,
  Entity,
  MetricDef,
  PositionFilter,
  SeasonInfo,
  Situation,
} from '../api/types';

export type ChartKind = 'card' | 'compare' | 'scatter' | 'leaderboard';

export const MAX_CARD_METRICS = 14;
export const MAX_COMPARE_PLAYERS = 3;
export const LEADERBOARD_SIZES = [10, 15, 20, 25] as const;
export const POSITIONS: readonly PositionFilter[] = ['all', 'F', 'D', 'C', 'L', 'R'];

export interface BaseState {
  season: number;
  situation: Situation;
  /** Minimum minutes of ice time; `null` means "use the season's suggestion". */
  minToi: number | null;
}

export interface CardState extends BaseState {
  player: number | null;
  metrics: string[];
}

export interface CompareState extends BaseState {
  players: number[];
  metrics: string[];
}

// ---------------------------------------------------------------------------
// Shared readers

export function seasonInfo(catalog: Catalog, season: number): SeasonInfo | undefined {
  return catalog.seasons.find((s) => s.id === season);
}

function readSeason(params: URLSearchParams, catalog: Catalog): number {
  const wanted = Number(params.get('season'));
  return seasonInfo(catalog, wanted)?.id ?? catalog.seasons[0]?.id ?? new Date().getFullYear();
}

function readSituation(params: URLSearchParams, catalog: Catalog, season: number): Situation {
  const available = seasonInfo(catalog, season)?.situations ?? ['5v5'];
  const wanted = params.get('sit') as Situation | null;
  return wanted && available.includes(wanted)
    ? wanted
    : available.includes('5v5')
      ? '5v5'
      : (available[0] ?? '5v5');
}

function readMinToi(params: URLSearchParams): number | null {
  const raw = params.get('min');
  if (raw === null || raw.trim() === '') return null;
  const value = Number(raw);
  return Number.isFinite(value) && value >= 0 && value <= 5000 ? Math.round(value) : null;
}

export function readBase(params: URLSearchParams, catalog: Catalog): BaseState {
  const season = readSeason(params, catalog);
  return { season, situation: readSituation(params, catalog, season), minToi: readMinToi(params) };
}

export function readList(params: URLSearchParams, key: string): string[] {
  return (params.get(key) ?? '')
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);
}

/**
 * A metric list. An absent parameter means "the defaults"; an empty one is the user's
 * choice, so unticking every metric does not bring the defaults back.
 */
function readMetricList(
  params: URLSearchParams,
  key: string,
  defs: readonly MetricDef[],
  max: number,
  fallback: readonly string[],
): string[] {
  const raw = readList(params, key);
  if (!params.has(key)) return [...fallback];
  const valid = new Set(defs.map((d) => d.id));
  const metrics = [...new Set(raw.filter((id) => valid.has(id)))].slice(0, max);
  // A list of metrics that no longer exist (an old link) also falls back.
  return raw.length > 0 && metrics.length === 0 ? [...fallback] : metrics;
}

export function readIds(params: URLSearchParams, key: string, max: number): number[] {
  return [
    ...new Set(
      readList(params, key)
        .map(Number)
        .filter((n) => Number.isInteger(n) && n > 0),
    ),
  ].slice(0, max);
}

export function readEntity(params: URLSearchParams, fallback: Entity): Entity {
  const wanted = params.get('entity');
  return wanted === 'skaters' || wanted === 'teams' ? wanted : fallback;
}

export function readPosition(params: URLSearchParams): PositionFilter {
  const wanted = params.get('pos') as PositionFilter | null;
  return wanted && POSITIONS.includes(wanted) ? wanted : 'all';
}

export function metricsFor(catalog: Catalog, entity: Entity): MetricDef[] {
  return entity === 'teams' ? catalog.metrics.team : catalog.metrics.skater;
}

/** The ice-time minimum actually applied: the user's, or the season's suggestion. */
export function effectiveMinToi(state: BaseState, catalog: Catalog): number {
  return state.minToi ?? seasonInfo(catalog, state.season)?.suggested_min_toi[state.situation] ?? 0;
}

// ---------------------------------------------------------------------------
// Writers

export function writeBase(state: BaseState): Record<string, string> {
  const out: Record<string, string> = { season: String(state.season), sit: state.situation };
  if (state.minToi !== null) out.min = String(state.minToi);
  return out;
}

/** Builds parameters in a fixed order. `undefined` is left out; an empty string is kept. */
export function toParams(record: Record<string, string | undefined>): URLSearchParams {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(record))
    if (value !== undefined) params.set(key, value);
  return params;
}

export const listOrNothing = (items: readonly (string | number)[]) =>
  items.length > 0 ? items.join(',') : undefined;

// ---------------------------------------------------------------------------
// Per-chart codecs

export function readCard(params: URLSearchParams, catalog: Catalog): CardState {
  const [player = null] = readIds(params, 'player', 1);
  return {
    ...readBase(params, catalog),
    player,
    metrics: readMetricList(
      params,
      'metrics',
      catalog.metrics.skater,
      MAX_CARD_METRICS,
      catalog.metrics.card_default,
    ),
  };
}

export function writeCard(state: CardState): URLSearchParams {
  return toParams({
    ...writeBase(state),
    player: state.player === null ? undefined : String(state.player),
    metrics: state.metrics.join(','),
  });
}

export function readCompare(params: URLSearchParams, catalog: Catalog): CompareState {
  return {
    ...readBase(params, catalog),
    players: readIds(params, 'players', MAX_COMPARE_PLAYERS),
    metrics: readMetricList(
      params,
      'metrics',
      catalog.metrics.skater,
      MAX_CARD_METRICS,
      catalog.metrics.card_default,
    ),
  };
}

export function writeCompare(state: CompareState): URLSearchParams {
  return toParams({
    ...writeBase(state),
    players: listOrNothing(state.players),
    metrics: state.metrics.join(','),
  });
}
