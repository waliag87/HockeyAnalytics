/**
 * Metrics for the chart builder: every catalog metric, plus custom formulas that
 * combine two of them (goals ÷ expected goals, CF% − xGF%, …).
 *
 * A formula is written into the URL as `op:a:b` (`div:goals_per60:ixg_per60`), which
 * survives copying and contains no characters that query strings mangle.
 */
import type { MetricDef, MetricValues, Polarity, Unit } from '../api/types';

export type Op = 'div' | 'sub' | 'add' | 'mul';

export interface Formula {
  op: Op;
  a: string;
  b: string;
}

export const OPS: readonly { op: Op; symbol: string; label: string }[] = [
  { op: 'div', symbol: '÷', label: 'divided by' },
  { op: 'sub', symbol: '−', label: 'minus' },
  { op: 'add', symbol: '+', label: 'plus' },
  { op: 'mul', symbol: '×', label: 'times' },
];

const OP_IDS = new Set<string>(OPS.map((o) => o.op));

export function parseFormula(id: string): Formula | null {
  const [op, a, b, ...rest] = id.split(':');
  if (rest.length > 0 || !op || !a || !b || !OP_IDS.has(op)) return null;
  return { op: op as Op, a, b };
}

export const formulaId = (f: Formula) => `${f.op}:${f.a}:${f.b}`;

/** A metric slot resolved against the catalog: its definition and how to compute it. */
export interface ResolvedMetric {
  id: string;
  def: MetricDef;
  /** Catalog metrics the API must return to compute this one. */
  operands: readonly string[];
  formula: Formula | null;
  compute: (values: MetricValues) => number | null;
}

function symbolFor(op: Op): string {
  return OPS.find((o) => o.op === op)?.symbol ?? op;
}

/** Combined polarity: a ratio or difference rises with A and falls with B. */
function combinePolarity(op: Op, a: Polarity, b: Polarity): Polarity {
  const flip = (p: Polarity): Polarity =>
    p === 'higher_is_better' ? 'lower_is_better' : p === 'lower_is_better' ? 'higher_is_better' : p;
  const second = op === 'div' || op === 'sub' ? flip(b) : b;
  if (a === second) return a;
  if (a === 'neutral') return second;
  if (second === 'neutral') return a;
  return 'neutral';
}

function combineUnit(op: Op, a: MetricDef, b: MetricDef): { unit: Unit; precision: number } {
  if ((op === 'add' || op === 'sub') && a.unit === b.unit)
    return { unit: a.unit, precision: Math.max(a.precision, b.precision) };
  return { unit: 'count', precision: 2 };
}

function apply(op: Op, a: number, b: number): number | null {
  switch (op) {
    case 'div':
      return b === 0 ? null : a / b;
    case 'sub':
      return a - b;
    case 'add':
      return a + b;
    case 'mul':
      return a * b;
  }
}

/** Resolves a slot (a catalog id or a formula). `null` when it names unknown metrics. */
export function resolveMetric(id: string, defs: readonly MetricDef[]): ResolvedMetric | null {
  const find = (metric: string) => defs.find((d) => d.id === metric);
  const formula = parseFormula(id);
  if (!formula) {
    const def = find(id);
    if (!def) return null;
    return { id, def, operands: [id], formula: null, compute: (v) => v[id] ?? null };
  }
  const a = find(formula.a);
  const b = find(formula.b);
  if (!a || !b) return null;
  const symbol = symbolFor(formula.op);
  const opLabel = OPS.find((o) => o.op === formula.op)?.label ?? formula.op;
  const def: MetricDef = {
    id,
    label: `${a.short_label} ${symbol} ${b.short_label}`,
    short_label: `${a.short_label} ${symbol} ${b.short_label}`,
    description: `Custom metric: ${a.label} ${opLabel} ${b.label}.`,
    category: 'custom',
    category_label: 'Custom',
    polarity: combinePolarity(formula.op, a.polarity, b.polarity),
    ...combineUnit(formula.op, a, b),
  };
  return {
    id,
    def,
    operands: [...new Set([a.id, b.id])],
    formula,
    compute: (v) => {
      const x = v[a.id];
      const y = v[b.id];
      if (x === null || x === undefined || y === null || y === undefined) return null;
      const result = apply(formula.op, x, y);
      return result !== null && Number.isFinite(result) ? result : null;
    },
  };
}

/**
 * Percentile rank on a 0–100 scale with mid-ranks for ties, oriented so higher is
 * better: the same convention as the server's `percentile_of` and `orient`.
 */
export function percentileOf(value: number, sorted: readonly number[], polarity: Polarity) {
  if (sorted.length === 0 || !Number.isFinite(value)) return null;
  let below = 0;
  let equal = 0;
  for (const v of sorted) {
    if (v < value) below++;
    else if (v === value) equal++;
    else break;
  }
  const raw = ((below + equal / 2) / sorted.length) * 100;
  return polarity === 'lower_is_better' ? 100 - raw : raw;
}

export function median(sorted: readonly number[]): number | null {
  if (sorted.length === 0) return null;
  const mid = Math.floor(sorted.length / 2);
  const hi = sorted[mid] ?? 0;
  return sorted.length % 2 ? hi : ((sorted[mid - 1] ?? hi) + hi) / 2;
}

/** "For" metrics and their "against" partners: the most common thing to combine. */
const PAIRS: readonly [RegExp, string][] = [
  [/^xgf/, 'xga'],
  [/^gf/, 'ga'],
  [/^cf/, 'ca'],
  [/^ff/, 'fa'],
  [/^sf/, 'sa'],
  [/^hdcf/, 'hdca'],
  [/^goals_per60$/, 'ixg_per60'],
  [/^goals$/, 'ixg'],
];

/** The natural partner of a metric, if the catalog has one: xGF/60 pairs with xGA/60. */
export function partnerOf(id: string, defs: readonly MetricDef[]): string | null {
  for (const [pattern, swap] of PAIRS) {
    if (!pattern.test(id)) continue;
    const candidate = id.replace(pattern, swap);
    if (candidate !== id && defs.some((d) => d.id === candidate)) return candidate;
  }
  return null;
}
