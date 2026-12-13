import { headerLayout } from '../../charts/header';
import { skaterMetrics } from '../../test/fixtures';
import type { Entry } from '../data';
import { resolveMetric, type ResolvedMetric } from '../formula';
import { formatTick, paddedNonNegative } from './common';
import {
  MIN_BAR_ROW,
  MIN_GRID_ROW,
  NARROW_GRID_COLUMNS,
  barCapacity,
  barGeometry,
  gridCapacity,
  gridGeometry,
  prefersDots,
} from './layout';
import type { BarRow } from './model';

const slot = (id: string): ResolvedMetric => resolveMetric(id, skaterMetrics)!;

function entry(i: number): Entry {
  return {
    id: String(i),
    label: `P${String(i)}`,
    name: `Player ${String(i)}`,
    detail: 'EDM, C',
    team: 'EDM',
    position: 'C',
    values: {},
    percentiles: {},
  };
}

const rows = (n: number, rank = (i: number) => i + 1): BarRow[] =>
  Array.from({ length: n }, (_, i) => ({ entry: entry(i), value: 10 - i, rank: rank(i) }));

const wide = headerLayout(800, 'A title', ['A subtitle'], { compact: true });
const narrowHeader = headerLayout(340, 'A title', ['A subtitle']);

describe('barGeometry', () => {
  it('fits every row inside a fixed artboard', () => {
    const geo = barGeometry(800, 450, wide, rows(20));
    expect(geo.stacked).toBe(false);
    expect(geo.height).toBe(450);
    expect(geo.top + geo.bodyHeight + 16 + wide.footer).toBeLessThanOrEqual(450 + 1e-9);
    expect(geo.rowHeight).toBeGreaterThanOrEqual(MIN_BAR_ROW);
  });

  it('grows to its content without a fixed height', () => {
    const geo = barGeometry(800, undefined, wide, rows(5));
    expect(geo.rowHeight).toBe(32);
    expect(geo.height).toBe(geo.top + 5 * 32 + 16 + wide.footer);
  });

  it('stacks names above the bars on narrow screens', () => {
    const geo = barGeometry(340, undefined, narrowHeader, rows(3));
    expect(geo.stacked).toBe(true);
    expect(geo.rowHeight).toBe(46);
  });

  it('leaves a gap where the ranks jump', () => {
    const geo = barGeometry(
      800,
      undefined,
      wide,
      rows(3, (i) => (i === 2 ? 30 : i + 1)),
    );
    expect(geo.gaps).toEqual([0, 0, 14]);
    expect(geo.offsets).toEqual([0, 0, 14]);
    expect(geo.bodyHeight).toBe(3 * 32 + 14);
  });
});

describe('barCapacity', () => {
  it('counts the rows a fixed artboard holds at the smallest row height', () => {
    const fits = barCapacity(450, wide);
    expect(barGeometry(800, 450, wide, rows(fits)).rowHeight).toBeGreaterThanOrEqual(MIN_BAR_ROW);
    expect(barCapacity(450, wide, 2)).toBeLessThan(fits);
    expect(barCapacity(900, wide)).toBeGreaterThan(fits);
  });

  it('never drops below three bars', () => {
    expect(barCapacity(60, wide)).toBe(3);
  });
});

describe('gridGeometry', () => {
  const slots = ['points_per60', 'goals_per60', 'xgf_pct', 'cf_pct', 'toi_per_gp', 'ixg_per60']
    .map((id) => resolveMetric(id, skaterMetrics))
    .filter((s): s is ResolvedMetric => s !== null);

  it('keeps every column on wide layouts', () => {
    const geo = gridGeometry(800, undefined, wide, [entry(1), entry(2)], slots);
    expect(geo.narrow).toBe(false);
    expect(geo.columns).toHaveLength(slots.length);
    expect(geo.hiddenColumns).toBe(0);
    expect(geo.showDetail).toBe(true);
  });

  it('drops columns on narrow layouts and says how many', () => {
    const geo = gridGeometry(340, undefined, narrowHeader, [entry(1)], slots);
    expect(geo.narrow).toBe(true);
    expect(geo.columns).toHaveLength(Math.min(NARROW_GRID_COLUMNS, slots.length));
    expect(geo.hiddenColumns).toBe(slots.length - geo.columns.length);
    expect(geo.showDetail).toBe(false);
    expect(geo.nameWidth).toBeLessThanOrEqual(340 * 0.34);
  });

  it('fits rows to a fixed artboard and agrees with gridCapacity', () => {
    const many = Array.from({ length: 40 }, (_, i) => entry(i));
    const fits = gridCapacity(800, 450, wide, many, slots);
    const geo = gridGeometry(800, 450, wide, many.slice(0, fits), slots);
    expect(geo.rowH).toBeGreaterThanOrEqual(MIN_GRID_ROW);
    expect(geo.gridBottom + 18 + wide.footer).toBeLessThanOrEqual(450 + 1e-9);
    expect(fits).toBeLessThan(many.length);
  });
});

describe('prefersDots', () => {
  it('switches to dots when every value sits far from zero', () => {
    expect(prefersDots([2.1, 2.3, 2.6], false)).toBe(true);
    expect(prefersDots([-2.6, -2.1], false)).toBe(true);
  });

  it('keeps bars when zero is a meaningful baseline', () => {
    expect(prefersDots([0.4, 2.6], false)).toBe(false);
    expect(prefersDots([-1, 1], false)).toBe(false);
    expect(prefersDots([2.1, 2.6], true)).toBe(false);
    expect(prefersDots([2.1], false)).toBe(false);
  });
});

describe('axis helpers', () => {
  it('never pads a non-negative extent below zero', () => {
    const [lo, hi] = paddedNonNegative([0, 10]);
    expect(lo).toBe(0);
    expect(hi).toBeGreaterThan(10);
    const [nlo, nhi] = paddedNonNegative([-10, -1]);
    expect(nlo).toBeLessThan(-10);
    expect(nhi).toBeLessThanOrEqual(0);
    const [mlo, mhi] = paddedNonNegative([-1, 1]);
    expect(mlo).toBeLessThan(-1);
    expect(mhi).toBeGreaterThan(1);
  });

  it('formats ticks with the decimals their step needs', () => {
    const def = slot('points_per60').def;
    expect(formatTick(2, [1, 2, 3], def)).toBe('2');
    expect(formatTick(2.5, [2, 2.5, 3], def)).toBe('2.5');
    expect(formatTick(2.25, [2.2, 2.25, 2.3], def)).toBe('2.25');
  });
});
