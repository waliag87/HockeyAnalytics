/**
 * The chart builder's state, read from and written to the URL like every other
 * studio: untrusted parameters are validated against the catalog, unknown values
 * fall back to defaults, and the writer produces one canonical query string.
 */
import type { Catalog, Entity, MetricDef, PositionFilter } from '../api/types';
import {
  listOrNothing,
  metricsFor,
  readBase,
  readEntity,
  readList,
  readPosition,
  toParams,
  writeBase,
  type BaseState,
} from '../lib/chartState';
import { resolveMetric, type ResolvedMetric } from './formula';

export type BuilderChart = 'scatter' | 'bar' | 'distribution' | 'trend' | 'heatmap';
export const BUILDER_CHARTS: readonly BuilderChart[] = [
  'scatter',
  'bar',
  'distribution',
  'trend',
  'heatmap',
];

export type ColorBy = 'none' | 'position' | 'metric';

/**
 * Artboards: a fixed layout size, drawn at half the exported pixel size so the type
 * scale stays the same, and exported at 2×. "fit" follows the screen.
 */
export type Artboard = 'wide' | 'portrait' | 'square' | 'article' | 'fit';
export const ARTBOARDS: Record<
  Artboard,
  { label: string; note: string; width: number | null; height: number | null }
> = {
  wide: {
    label: '16:9',
    note: 'Downloads at 1600 × 900, for social posts.',
    width: 800,
    height: 450,
  },
  portrait: {
    label: '4:5',
    note: 'Downloads at 1080 × 1350, for phones.',
    width: 540,
    height: 675,
  },
  square: { label: 'Square', note: 'Downloads at 1080 × 1080.', width: 540, height: 540 },
  article: {
    label: 'Article',
    note: 'Downloads 1200 wide; as tall as the chart needs.',
    width: 600,
    height: null,
  },
  fit: {
    label: 'Fit screen',
    note: 'Follows your screen; downloads at least 1600 wide.',
    width: null,
    height: null,
  },
};
/** The chart's background: the site's current theme, or always light or dark. */
export type Background = 'auto' | 'light' | 'dark';
export type Scale = 'value' | 'percentile';

export interface BuilderSpec extends BaseState {
  chart: BuilderChart;
  entity: Entity;
  position: PositionFilter;
  /** Show only these teams (codes). Empty means every team. */
  teams: string[];
  /** Scatter axes. */
  x: string;
  y: string;
  /** Scatter extras: a metric for point size, and what colours points. */
  size: string | null;
  colorBy: ColorBy;
  color: string | null;
  fit: boolean;
  /** The one metric of a bar, distribution or trend chart. */
  metric: string;
  /** Heatmap columns. */
  metrics: string[];
  /** Player ids or team codes: highlighted, or the rows/lines when the chart needs a pick. */
  picks: string[];
  count: number;
  order: 'desc' | 'asc';
  scale: Scale;
  title: string | null;
  subtitle: string | null;
  artboard: Artboard;
  background: Background;
}

/** The API returns at most 16 metrics per request; formulas count both operands. */
export const MAX_OPERANDS = 16;
export const MAX_HEATMAP_METRICS = 12;
export const MAX_TREND_LINES = 4;
export const MAX_PICKS = 12;
export const COUNTS = [10, 15, 20, 25, 30, 40, 50] as const;
const MAX_TEXT = 140;

interface Defaults {
  x: string;
  y: string;
  metric: string;
  metrics: readonly string[];
}

const DEFAULTS: Record<Entity, Defaults> = {
  skaters: {
    x: 'ixg_per60',
    y: 'goals_per60',
    metric: 'points_per60',
    metrics: [
      'toi_per_gp',
      'goals_per60',
      'primary_assists_per60',
      'ixg_per60',
      'xgf_pct',
      'rel_xgf_pct',
      'cf_pct',
      'penalty_diff_per60',
    ],
  },
  teams: {
    x: 'xga_per60',
    y: 'xgf_per60',
    metric: 'xgf_pct',
    metrics: ['point_pct', 'gf_per60', 'ga_per60', 'xgf_pct', 'cf_pct', 'hdcf_pct', 'pdo', 'gsax'],
  },
};

/** The first valid metric among the candidates, or the entity's first metric. */
function pick(defs: readonly MetricDef[], ...candidates: (string | null | undefined)[]): string {
  for (const id of candidates) if (id && resolveMetric(id, defs)) return id;
  return defs[0]?.id ?? '';
}

function readText(params: URLSearchParams, key: string): string | null {
  const raw = params.get(key)?.trim();
  return raw ? raw.slice(0, MAX_TEXT) : null;
}

function readCount(params: URLSearchParams): number {
  const wanted = Number(params.get('n'));
  return (COUNTS as readonly number[]).includes(wanted) ? wanted : 20;
}

function readArtboard(params: URLSearchParams): Artboard {
  const wanted = params.get('art') as Artboard | null;
  return wanted && wanted in ARTBOARDS ? wanted : 'wide';
}

function readChart(params: URLSearchParams): BuilderChart {
  const wanted = params.get('chart') as BuilderChart | null;
  return wanted && BUILDER_CHARTS.includes(wanted) ? wanted : 'scatter';
}

export function readBuilder(params: URLSearchParams, catalog: Catalog): BuilderSpec {
  const entity = readEntity(params, 'skaters');
  const defs = metricsFor(catalog, entity);
  const defaults = DEFAULTS[entity];
  const validTeams = new Set(catalog.teams.map((t) => t.code));
  const colorRaw = params.get('color');
  const colorBy: ColorBy =
    colorRaw === 'position' && entity === 'skaters'
      ? 'position'
      : colorRaw && resolveMetric(colorRaw, defs)
        ? 'metric'
        : 'none';
  const metrics = [...new Set(readList(params, 'metrics'))]
    .filter((id) => resolveMetric(id, defs))
    .slice(0, MAX_HEATMAP_METRICS);
  const picks = [...new Set(readList(params, 'picks'))]
    .filter((id) => (entity === 'teams' ? validTeams.has(id) : /^\d{1,9}$/.test(id)))
    .slice(0, MAX_PICKS);
  const sizeRaw = params.get('size');
  return {
    ...readBase(params, catalog),
    chart: readChart(params),
    entity,
    position: entity === 'skaters' ? readPosition(params) : 'all',
    teams: entity === 'skaters' ? readList(params, 'teams').filter((t) => validTeams.has(t)) : [],
    x: pick(defs, params.get('x'), defaults.x),
    y: pick(defs, params.get('y'), defaults.y),
    size: sizeRaw && resolveMetric(sizeRaw, defs) ? sizeRaw : null,
    colorBy,
    color: colorBy === 'metric' ? colorRaw : null,
    fit: params.get('fit') === '1',
    metric: pick(defs, params.get('metric'), defaults.metric),
    metrics:
      params.has('metrics') && metrics.length > 0
        ? metrics
        : defaults.metrics.filter((id) => resolveMetric(id, defs)),
    picks,
    count: readCount(params),
    order: params.get('order') === 'asc' ? 'asc' : 'desc',
    scale: params.get('scale') === 'pct' ? 'percentile' : 'value',
    title: readText(params, 'title'),
    subtitle: readText(params, 'sub'),
    artboard: readArtboard(params),
    background:
      params.get('bg') === 'dark' ? 'dark' : params.get('bg') === 'light' ? 'light' : 'auto',
  };
}

/** Which settings a chart type draws with. */
export const USES: Record<
  BuilderChart,
  {
    axes: boolean;
    metric: boolean;
    metrics: boolean;
    count: boolean;
    order: boolean;
    scale: boolean;
  }
> = {
  scatter: { axes: true, metric: false, metrics: false, count: false, order: false, scale: false },
  bar: { axes: false, metric: true, metrics: false, count: true, order: true, scale: true },
  distribution: {
    axes: false,
    metric: true,
    metrics: false,
    count: false,
    order: false,
    scale: false,
  },
  trend: { axes: false, metric: true, metrics: false, count: false, order: false, scale: true },
  heatmap: { axes: false, metric: false, metrics: true, count: true, order: false, scale: true },
};

/**
 * Writes the settings the chart draws with, plus any other setting the user changed,
 * so switching chart type and back keeps every choice.
 */
export function writeBuilder(spec: BuilderSpec): URLSearchParams {
  const uses = USES[spec.chart];
  const defaults = DEFAULTS[spec.entity];
  const keep = (relevant: boolean, value: string, fallback: string) =>
    relevant || value !== fallback ? value : undefined;
  const color =
    spec.colorBy === 'position' ? 'position' : spec.colorBy === 'metric' ? spec.color : null;
  return toParams({
    chart: spec.chart,
    entity: spec.entity,
    ...writeBase(spec),
    pos: spec.entity === 'skaters' && spec.position !== 'all' ? spec.position : undefined,
    teams: listOrNothing(spec.teams),
    x: keep(uses.axes, spec.x, defaults.x),
    y: keep(uses.axes, spec.y, defaults.y),
    size: spec.size ?? undefined,
    color: color ?? undefined,
    fit: spec.fit ? '1' : undefined,
    metric: keep(uses.metric, spec.metric, defaults.metric),
    metrics: keep(uses.metrics, spec.metrics.join(','), defaults.metrics.join(',')),
    picks: listOrNothing(spec.picks),
    n: keep(uses.count, String(spec.count), '20'),
    order: spec.order === 'asc' ? 'asc' : undefined,
    scale: spec.scale === 'percentile' ? 'pct' : undefined,
    title: spec.title ?? undefined,
    sub: spec.subtitle ?? undefined,
    art: spec.artboard === 'wide' ? undefined : spec.artboard,
    bg: spec.background === 'auto' ? undefined : spec.background,
  });
}

/** Default metrics for an entity, for resetting after the entity changes. */
export function defaultsFor(entity: Entity): Defaults {
  return DEFAULTS[entity];
}

/** The metric slots a spec draws, resolved, in a stable order. */
export function slotsOf(spec: BuilderSpec, defs: readonly MetricDef[]): ResolvedMetric[] {
  const ids =
    spec.chart === 'scatter'
      ? [spec.x, spec.y, spec.size, spec.colorBy === 'metric' ? spec.color : null]
      : spec.chart === 'heatmap'
        ? spec.metrics
        : [spec.metric];
  const seen = new Set<string>();
  const out: ResolvedMetric[] = [];
  for (const id of ids) {
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const resolved = resolveMetric(id, defs);
    if (resolved) out.push(resolved);
  }
  return out;
}

/** Catalog metrics the API must return, capped at the API's limit. */
export function operandsOf(slots: readonly ResolvedMetric[]): string[] {
  return [...new Set(slots.flatMap((s) => s.operands))].slice(0, MAX_OPERANDS);
}
