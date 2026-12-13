/**
 * The data side of the builder charts: which rows each chart draws, the layout
 * algorithms that need no React, and the plain-language summaries charts carry for
 * assistive technology.
 */
import type { Position } from '../../api/types';
import { formatValue, midSentence } from '../../lib/format';
import type { Entry, Frame } from '../data';
import { median, type ResolvedMetric } from '../formula';
import type { Scale } from '../spec';
import { bestFirst, formatPlotted, plotted, type Fit } from './common';

export interface BarRow {
  entry: Entry;
  value: number;
  /** Rank among everyone shown, best first. */
  rank: number;
}

export interface SwarmGroup {
  key: string;
  label: string;
  entries: readonly Entry[];
}

export interface TrendLine {
  id: string;
  name: string;
  label: string;
  /** One value per season, null where the entry has no qualifying season. */
  values: (number | null)[];
  /** Team and position per season, for tooltips. */
  details: (string | null)[];
}

export interface TrendData {
  seasons: { id: number; label: string }[];
  lines: TrendLine[];
  median: (number | null)[];
  /** True when the lines are the latest season's leaders rather than picks. */
  leaders: boolean;
}

/**
 * The rows a bar chart draws: the top (or bottom) `count`, plus any highlighted
 * entries outside that range, each keeping its true rank.
 */
export function barRows(
  entries: readonly Entry[],
  slot: ResolvedMetric,
  scale: Scale,
  order: 'desc' | 'asc',
  count: number,
  picks: ReadonlySet<string>,
): BarRow[] {
  const cmp = bestFirst(slot, scale);
  const ranked = entries
    .map((entry) => ({ entry, value: plotted(entry, slot, scale) }))
    .filter((r): r is { entry: Entry; value: number } => r.value !== null)
    .sort((a, b) => cmp(a.value, b.value) || a.entry.name.localeCompare(b.entry.name))
    .map((r, i) => ({ ...r, rank: i + 1 }));
  const ordered = order === 'asc' ? [...ranked].reverse() : ranked;
  return ordered.filter((r, i) => i < count || picks.has(r.entry.id));
}

export function barSummary(rows: readonly BarRow[], slot: ResolvedMetric, scale: Scale): string {
  const first = rows[0];
  if (!first) return 'No entries match these filters.';
  const what =
    scale === 'percentile'
      ? `${midSentence(slot.def.label)} percentile`
      : midSentence(slot.def.label);
  const last = rows.at(-1);
  return `${rows.length} bars ranked by ${what}. ${first.entry.name} is first at ${formatPlotted(first.value, slot, scale)}${
    last && last !== first
      ? `; ${last.entry.name} is last at ${formatPlotted(last.value, slot, scale)}`
      : ''
  }.`;
}

/** Forwards and defence get their own rows; everything else is one group. */
export function swarmGroups(entries: readonly Entry[], split: boolean): SwarmGroup[] {
  if (!split) return [{ key: 'all', label: '', entries }];
  const forwards = entries.filter((e) => e.position !== 'D');
  const defence = entries.filter((e) => e.position === 'D');
  return [
    { key: 'F', label: 'Forwards', entries: forwards },
    { key: 'D', label: 'Defence', entries: defence },
  ].filter((g) => g.entries.length > 0);
}

/**
 * Beeswarm layout: each dot keeps its x and takes the free vertical offset nearest the
 * centre line, so dots never overlap and the outline traces the distribution.
 */
export function beeswarm(xs: readonly number[], radius: number): number[] {
  const order = xs.map((x, i) => ({ x, i })).sort((a, b) => a.x - b.x);
  const placed: { x: number; y: number }[] = [];
  const out = new Array<number>(xs.length).fill(0);
  const d = radius * 2 + 0.5;
  let start = 0;
  for (const { x, i } of order) {
    while (start < placed.length && (placed[start]?.x ?? 0) < x - d) start++;
    const near = placed.slice(start);
    let y = 0;
    for (let k = 0; k < near.length * 16 + 1; k++) {
      // 0, +1, −1, +2, −2 … steps of a quarter diameter.
      const step = Math.ceil(k / 2) * (k % 2 === 0 ? -1 : 1) * (d / 4);
      if (near.every((p) => Math.hypot(p.x - x, p.y - step) >= d)) {
        y = step;
        break;
      }
    }
    placed.push({ x, y });
    out[i] = y;
  }
  return out;
}

export function distributionSummary(groups: readonly SwarmGroup[], slot: ResolvedMetric): string {
  const all = groups.flatMap((g) => g.entries);
  const values = all.map((e) => e.values[slot.id]).filter((v): v is number => v != null);
  if (values.length === 0) return 'No entries match these filters.';
  const sorted = [...values].sort((a, b) => a - b);
  const cmp = bestFirst(slot, 'value');
  const best = [...all].sort((a, b) => cmp(a.values[slot.id] ?? 0, b.values[slot.id] ?? 0))[0];
  return `Distribution of ${midSentence(slot.def.label)} across ${values.length} entries, from ${formatValue(sorted[0], slot.def)} to ${formatValue(sorted.at(-1), slot.def)}, with a median of ${formatValue(median(sorted), slot.def)}. ${best?.name ?? ''} leads.`;
}

/**
 * Heatmap rows: the picks when there are any, otherwise the top `count` by the
 * average percentile across the columns.
 */
export function heatmapRows(
  entries: readonly Entry[],
  slots: readonly ResolvedMetric[],
  picks: readonly string[],
  count: number,
): Entry[] {
  if (picks.length > 0) {
    const byId = new Map(entries.map((e) => [e.id, e]));
    return picks.map((id) => byId.get(id)).filter((e): e is Entry => e !== undefined);
  }
  const score = (e: Entry) => {
    const ps = slots.map((s) => e.percentiles[s.id]).filter((p): p is number => p != null);
    return ps.length === 0 ? -1 : ps.reduce((a, b) => a + b, 0) / ps.length;
  };
  return [...entries]
    .map((e) => ({ e, s: score(e) }))
    .sort((a, b) => b.s - a.s || a.e.name.localeCompare(b.e.name))
    .slice(0, count)
    .map((r) => r.e);
}

export function heatmapSummary(rows: readonly Entry[], slots: readonly ResolvedMetric[]): string {
  if (rows.length === 0 || slots.length === 0) return 'No entries match these filters.';
  const strongest = rows.map((e) => {
    const best = slots.reduce((a, b) =>
      (e.percentiles[b.id] ?? -1) > (e.percentiles[a.id] ?? -1) ? b : a,
    );
    return `${e.name} is strongest in ${best.def.short_label}`;
  });
  return `Percentile heatmap of ${rows.length} rows across ${slots.length} metrics. ${strongest.slice(0, 5).join('; ')}.`;
}

export function scatterSummary(
  entries: readonly Entry[],
  x: ResolvedMetric,
  y: ResolvedMetric,
  fit: Fit | null,
): string {
  if (entries.length === 0) return 'No data points match these filters.';
  const best = (slot: ResolvedMetric) =>
    entries.reduce((a, b) =>
      (b.percentiles[slot.id] ?? -1) > (a.percentiles[slot.id] ?? -1) ? b : a,
    );
  const parts = [
    `${entries.length} points.`,
    `${best(x).name} ranks highest on ${x.def.label}.`,
    `${best(y).name} ranks highest on ${y.def.label}.`,
  ];
  if (fit) parts.push(`The correlation between them is ${fit.r.toFixed(2)}.`);
  return parts.join(' ');
}

export const POSITION_ORDER: readonly Position[] = ['C', 'L', 'R', 'D'];

export const POSITION_LABEL: Record<Position, string> = {
  C: 'Centres',
  L: 'Left wings',
  R: 'Right wings',
  D: 'Defence',
};

/**
 * Season-by-season series for the picked entries, or, with no picks, for the
 * latest season's top three.
 */
export function trendData(
  frames: readonly Frame[],
  slot: ResolvedMetric,
  scale: Scale,
  picks: readonly string[],
  max: number,
): TrendData {
  const latest = frames.at(-1);
  let ids = picks.slice(0, max);
  const leaders = ids.length === 0;
  if (leaders && latest) {
    const cmp = bestFirst(slot, scale);
    ids = latest.population
      .map((e) => ({ id: e.id, v: plotted(e, slot, scale) }))
      .filter((r): r is { id: string; v: number } => r.v !== null)
      .sort((a, b) => cmp(a.v, b.v))
      .slice(0, 3)
      .map((r) => r.id);
  }
  const lines = ids.map((id) => {
    const found = frames.map((f) => f.population.find((e) => e.id === id) ?? null);
    const named = [...found].reverse().find((e) => e !== null);
    return {
      id,
      name: named?.name ?? id,
      label: named?.label ?? id,
      values: found.map((e) => (e ? plotted(e, slot, scale) : null)),
      details: found.map((e) => e?.detail ?? null),
    };
  });
  return {
    seasons: frames.map((f) => ({ id: f.season, label: f.seasonLabel })),
    lines: lines.filter((l) => l.values.some((v) => v !== null)),
    median: frames.map((f) => (scale === 'percentile' ? 50 : (f.medians[slot.id] ?? null))),
    leaders,
  };
}

export function trendSummary(data: TrendData, slot: ResolvedMetric, scale: Scale): string {
  if (data.lines.length === 0) return 'No seasons match these settings.';
  const first = data.seasons[0]?.label ?? '';
  const last = data.seasons.at(-1)?.label ?? '';
  const parts = data.lines.map((l) => {
    const known = l.values.map((v, i) => ({ v, i })).filter((p) => p.v !== null);
    const a = known[0];
    const b = known.at(-1);
    if (!a || !b) return '';
    return `${l.name} went from ${formatPlotted(a.v, slot, scale)} in ${data.seasons[a.i]?.label} to ${formatPlotted(b.v, slot, scale)} in ${data.seasons[b.i]?.label}.`;
  });
  const what =
    scale === 'percentile'
      ? `${midSentence(slot.def.label)} percentile`
      : midSentence(slot.def.label);
  return `${what} by season, ${first} to ${last}. ${parts.join(' ')}`;
}

/** Spreads label baselines at least `gap` apart within [top, bottom], keeping order. */
export function spreadEnds(ys: readonly number[], gap: number, top: number, bottom: number) {
  const order = ys.map((y, i) => ({ y: y + 4, i })).sort((a, b) => a.y - b.y);
  const placed = order.map((o) => o.y);
  for (let k = 1; k < placed.length; k++)
    placed[k] = Math.max(placed[k] ?? 0, (placed[k - 1] ?? 0) + gap);
  const overflow = (placed.at(-1) ?? 0) - bottom;
  if (overflow > 0) {
    for (let k = placed.length - 1; k >= 0; k--) {
      const limit = k === placed.length - 1 ? bottom : (placed[k + 1] ?? bottom) - gap;
      placed[k] = Math.min(placed[k] ?? 0, limit);
    }
  }
  for (let k = 0; k < placed.length; k++) placed[k] = Math.max(placed[k] ?? 0, top + k * gap);
  const out = new Array<number>(ys.length);
  order.forEach((o, k) => (out[o.i] = placed[k] ?? o.y));
  return out;
}
