/** Geometry and wording the builder charts share. */
import type { MetricDef, SourceAttribution } from '../../api/types';
import { formatPercentile, formatValue, ordinal } from '../../lib/format';
import type { ChartTheme } from '../../theme/chartTheme';
import type { Entry } from '../data';
import type { ResolvedMetric } from '../formula';
import type { Scale } from '../spec';

/** Props every builder chart takes. */
export interface ChartBase {
  id: string;
  title: string;
  subtitles: readonly string[];
  sources: readonly SourceAttribution[];
  width: number;
  theme: ChartTheme;
  highlight: ReadonlySet<string>;
  /** Colours for focused entities, c1–c4 in the order they were picked. */
  paint: ReadonlyMap<string, string>;
  /** Target height (a fixed artboard); charts with flexible bodies fill it. */
  height?: number | undefined;
  onToggle?: ((id: string) => void) | undefined;
}

/** Focus colours: the first four picks take the categorical slots, later ones ink. */
export function focusPaint(picks: readonly string[], theme: ChartTheme): Map<string, string> {
  return new Map(picks.map((id, i) => [id, i < 4 ? theme.series[i as 0 | 1 | 2 | 3] : theme.ink]));
}

/** A stand-in definition for axes that show percentiles rather than values. */
export function percentileDef(def: MetricDef): MetricDef {
  return {
    ...def,
    id: `${def.id}__pct`,
    label: `${def.label} percentile`,
    short_label: `${def.short_label} percentile`,
    unit: 'count',
    precision: 0,
    polarity: 'higher_is_better',
  };
}

/** The number a chart plots for an entry: its value, or its percentile. */
export function plotted(entry: Entry, slot: ResolvedMetric, scale: Scale): number | null {
  const v = scale === 'percentile' ? entry.percentiles[slot.id] : entry.values[slot.id];
  return v === undefined || v === null || !Number.isFinite(v) ? null : v;
}

/** Tick labels drop the precision a value label needs. */
export function tickDef(def: MetricDef): MetricDef {
  return { ...def, precision: Math.min(def.precision, def.unit === 'percent' ? 0 : 2) };
}

/**
 * Tick labels with just the decimals the tick step needs: "1 2 3", "2.0 2.2 2.4",
 * "45%", never "1.00 2.00".
 */
export function formatTick(value: number, ticks: readonly number[], def: MetricDef): string {
  const step = ticks.length > 1 ? Math.abs((ticks[1] ?? 0) - (ticks[0] ?? 0)) : 1;
  const decimals = step > 0 ? Math.max(0, Math.min(3, -Math.floor(Math.log10(step) + 1e-9))) : 0;
  return formatValue(value, { ...def, precision: Math.min(decimals, def.precision) });
}

/**
 * Extent with a little air, never crossing zero when every value sits on one side of
 * it: a count or rate that cannot be negative never gets a negative axis.
 */
export function paddedNonNegative(values: readonly number[], air = 0.06): [number, number] {
  const [lo, hi] = padded(values, air);
  const min = Math.min(...values);
  const max = Math.max(...values);
  return [min >= 0 ? Math.max(0, lo) : lo, max <= 0 ? Math.min(0, hi) : hi];
}

/** A value with its percentile, for tooltips: "2.41 (87th percentile)". */
export function valueWithRank(entry: Entry, slot: ResolvedMetric): string {
  const value = formatValue(entry.values[slot.id], slot.def);
  const p = entry.percentiles[slot.id];
  return p === null || p === undefined ? value : `${value} (${ordinal(p)} percentile)`;
}

export function rowsFor(entry: Entry, slots: readonly ResolvedMetric[]) {
  return slots.map((s) => ({ label: s.def.short_label, value: valueWithRank(entry, s) }));
}

/** Data extent with a little air on both sides. */
export function padded(values: readonly number[], air = 0.06): [number, number] {
  if (values.length === 0) return [0, 1];
  const lo = Math.min(...values);
  const hi = Math.max(...values);
  const span = hi - lo || Math.abs(hi) || 1;
  return [lo - span * air, hi + span * air];
}

/** Best first: by value in the metric's direction (higher for neutral metrics). */
export function bestFirst(slot: ResolvedMetric, scale: Scale) {
  const lowerWins = scale === 'value' && slot.def.polarity === 'lower_is_better';
  return (a: number, b: number) => (lowerWins ? a - b : b - a);
}

export interface Fit {
  slope: number;
  intercept: number;
  /** Pearson correlation. */
  r: number;
}

/** Ordinary least squares, or null when it is undefined (fewer than 3 points, no spread). */
export function leastSquares(points: readonly { x: number; y: number }[]): Fit | null {
  const n = points.length;
  if (n < 3) return null;
  const mx = points.reduce((s, p) => s + p.x, 0) / n;
  const my = points.reduce((s, p) => s + p.y, 0) / n;
  let sxy = 0;
  let sxx = 0;
  let syy = 0;
  for (const p of points) {
    sxy += (p.x - mx) * (p.y - my);
    sxx += (p.x - mx) ** 2;
    syy += (p.y - my) ** 2;
  }
  if (sxx === 0 || syy === 0) return null;
  const slope = sxy / sxx;
  return { slope, intercept: my - slope * mx, r: sxy / Math.sqrt(sxx * syy) };
}

/**
 * Clips the segment a–b to a rectangle (Liang–Barsky), or returns null when it
 * misses the rectangle entirely.
 */
export function clipSegment(
  a: { x: number; y: number },
  b: { x: number; y: number },
  box: { x0: number; y0: number; x1: number; y1: number },
): [{ x: number; y: number }, { x: number; y: number }] | null {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  let t0 = 0;
  let t1 = 1;
  const edges: [number, number][] = [
    [-dx, a.x - box.x0],
    [dx, box.x1 - a.x],
    [-dy, a.y - box.y0],
    [dy, box.y1 - a.y],
  ];
  for (const [p, q] of edges) {
    if (p === 0) {
      if (q < 0) return null;
      continue;
    }
    const t = q / p;
    if (p < 0) t0 = Math.max(t0, t);
    else t1 = Math.min(t1, t);
    if (t0 > t1) return null;
  }
  return [
    { x: a.x + t0 * dx, y: a.y + t0 * dy },
    { x: a.x + t1 * dx, y: a.y + t1 * dy },
  ];
}

/** "87" for percentile scales, the formatted value otherwise. */
export function formatPlotted(v: number | null, slot: ResolvedMetric, scale: Scale): string {
  return scale === 'percentile' ? formatPercentile(v) : formatValue(v, slot.def);
}
