import { catalog, skaterMetrics, teamMetrics } from '../test/fixtures';
import { contrastRatio, percentileScale } from '../lib/color';
import { lightChartTheme } from '../theme/chartTheme';
import type { Entry, Frame } from './data';
import { autoDescription, autoTitle, legacyBuilderSearch, listNames, versus } from './describe';
import { resolveMetric, type ResolvedMetric } from './formula';
import { readBuilder, slotsOf, writeBuilder, type BuilderSpec } from './spec';
import { clipSegment, focusPaint, leastSquares, padded } from './charts/common';
import { barRows, beeswarm, spreadEnds, swarmGroups, trendData } from './charts/model';

const q = (s: string) => new URLSearchParams(s);
const read = (s: string) => readBuilder(q(s), catalog);
const slot = (id: string, defs = skaterMetrics): ResolvedMetric => resolveMetric(id, defs)!;

function entry(id: string, value: number | null, extra: Partial<Entry> = {}): Entry {
  return {
    id,
    label: id,
    name: `Player ${id}`,
    detail: '',
    team: 'EDM',
    position: 'C',
    values: { points_per60: value, xga_per60: value },
    percentiles: { points_per60: value === null ? null : value * 10 },
    ...extra,
  };
}

function frame(season: number, entries: Entry[]): Frame {
  return {
    season,
    seasonLabel: `${season}`,
    situationLabel: '5-on-5',
    sources: [],
    minToi: null,
    population: entries,
    entries,
    medians: { points_per60: 2 },
  };
}

describe('builder URL state', () => {
  it('defaults to a skater scatter with goals up the side', () => {
    expect(read('')).toMatchObject({
      chart: 'scatter',
      entity: 'skaters',
      y: 'goals_per60',
      colorBy: 'none',
      artboard: 'wide',
      background: 'auto',
      count: 20,
    });
  });

  it('rejects unknown chart types, metrics, picks and sizes', () => {
    const spec = read(
      'chart=pie&x=nope&metric=div:goals_per60:nope&picks=1,abc,1,2&n=7&art=huge&bg=pink&color=nope',
    );
    expect(spec).toMatchObject({
      chart: 'scatter',
      x: read('').x,
      metric: 'points_per60',
      picks: ['1', '2'],
      count: 20,
      artboard: 'wide',
      background: 'auto',
      colorBy: 'none',
      color: null,
    });
  });

  it('keeps only real team codes and drops skater filters for teams', () => {
    const spec = read('entity=teams&picks=TOR,XXX&pos=D&teams=EDM&color=position');
    expect(spec).toMatchObject({ picks: ['TOR'], position: 'all', teams: [], colorBy: 'none' });
  });

  it('accepts formulas wherever a metric goes', () => {
    const spec = read('chart=bar&metric=sub:points_per60:goals_per60&color=xgf_pct');
    expect(spec.metric).toBe('sub:points_per60:goals_per60');
    expect(spec.colorBy).toBe('metric');
    expect(slotsOf(spec, skaterMetrics).map((s) => s.id)).toEqual(['sub:points_per60:goals_per60']);
  });

  it('round-trips through the URL', () => {
    const spec = read(
      'chart=bar&metric=goals_per60&order=asc&n=10&scale=pct&title=Hello&art=square&bg=dark&picks=8478402',
    );
    expect(read(writeBuilder(spec).toString())).toEqual(spec);
  });

  it('writes only what the chart draws, plus anything changed from the default', () => {
    const bar = read('chart=bar&metric=points_per60');
    expect(writeBuilder(bar).has('y')).toBe(false);
    const changed: BuilderSpec = { ...bar, y: 'pdo' };
    expect(writeBuilder(changed).get('y')).toBe('pdo');
    const scatter = writeBuilder({ ...bar, chart: 'scatter' });
    expect(scatter.get('y')).toBe('goals_per60');
    expect(scatter.has('metric')).toBe(false);
    expect(scatter.has('n')).toBe(false);
  });

  it('trims long titles and ignores blank ones', () => {
    expect(read(`title=${'a'.repeat(200)}`).title).toHaveLength(140);
    expect(read('title=%20%20').title).toBeNull();
  });
});

describe('builder words', () => {
  it('writes short automatic titles', () => {
    const scatter = read('chart=scatter&x=xgf_per60&y=xga_per60');
    expect(autoTitle(scatter, slotsOf(scatter, skaterMetrics), [])).toBe(
      'Expected goals for vs against per 60',
    );
    const bar = read('chart=bar&metric=points_per60&order=asc');
    expect(autoTitle(bar, slotsOf(bar, skaterMetrics), [])).toBe('Lowest points per 60');
    const swarm = read('chart=distribution&metric=points_per60&pos=D');
    expect(autoTitle(swarm, slotsOf(swarm, skaterMetrics), [])).toBe(
      'Points per 60 across all defenders',
    );
    const grid = read('chart=heatmap&entity=teams&n=10');
    expect(autoTitle(grid, slotsOf(grid, teamMetrics), [])).toBe('Top 10 teams at a glance');
    expect(autoTitle(grid, slotsOf(grid, teamMetrics), ['A', 'B'])).toBe('A and B at a glance');
  });

  it('joins metric names on their shared words', () => {
    expect(versus('Expected goals for per 60', 'Expected goals against per 60')).toBe(
      'Expected goals for vs against per 60',
    );
    expect(versus('Goals per 60', 'Points per 60')).toBe('Goals vs points per 60');
    expect(versus('PDO', 'Expected goal share')).toBe('PDO vs expected goal share');
  });

  it('says which end a ranking starts from, for metrics where lower is better', () => {
    const spec = read('chart=bar&entity=teams&metric=xga_per60');
    const slots = slotsOf(spec, teamMetrics);
    expect(autoDescription(spec, slots, 32, null, false)).toBe(
      'Expected goals against per 60, lowest (best) first, among 32 teams.',
    );
    const worst = { ...spec, order: 'asc' as const };
    expect(autoTitle(worst, slots, [])).toBe('Highest expected goals against per 60');
  });

  it('lists names in plain English', () => {
    expect(listNames([])).toBe('');
    expect(listNames(['A'])).toBe('A');
    expect(listNames(['A', 'B', 'C'])).toBe('A, B and C');
  });

  it('maps retired studio links onto the builder', () => {
    expect(legacyBuilderSearch('scatter', '?entity=teams&x=gsax&y=pdo&hl=TOR,EDM')).toBe(
      '?chart=scatter&entity=teams&x=gsax&y=pdo&picks=TOR,EDM',
    );
    expect(legacyBuilderSearch('leaderboard', '?metric=goals_per60&team=TOR&n=10')).toBe(
      '?chart=bar&metric=goals_per60&n=10&teams=TOR',
    );
  });
});

describe('builder chart models', () => {
  const points = slot('points_per60');

  it('ranks bars best first and keeps picks outside the cut with their true rank', () => {
    const entries = [entry('a', 1), entry('b', 3), entry('c', 2), entry('d', null)];
    const rows = barRows(entries, points, 'value', 'desc', 1, new Set(['a']));
    expect(rows.map((r) => [r.entry.id, r.rank])).toEqual([
      ['b', 1],
      ['a', 3],
    ]);
    const lowest = barRows(entries, points, 'value', 'asc', 2, new Set());
    expect(lowest.map((r) => r.entry.id)).toEqual(['a', 'c']);
  });

  it('ranks lower-is-better metrics with the smallest value first', () => {
    const against = slot('xga_per60', teamMetrics);
    const rows = barRows([entry('a', 3), entry('b', 1)], against, 'value', 'desc', 5, new Set());
    expect(rows.map((r) => r.entry.id)).toEqual(['b', 'a']);
  });

  it('splits a swarm into forwards and defence only when asked', () => {
    const entries = [entry('a', 1), entry('b', 2, { position: 'D' })];
    expect(swarmGroups(entries, true).map((g) => g.label)).toEqual(['Forwards', 'Defence']);
    expect(swarmGroups(entries, false)).toHaveLength(1);
    expect(swarmGroups([entry('a', 1)], true).map((g) => g.key)).toEqual(['F']);
  });

  it('lays out a beeswarm with no overlapping dots', () => {
    const xs = [10, 10, 10, 11, 12, 40, 10.5];
    const ys = beeswarm(xs, 3);
    for (let i = 0; i < xs.length; i++)
      for (let j = i + 1; j < xs.length; j++)
        expect(Math.hypot(xs[i]! - xs[j]!, ys[i]! - ys[j]!)).toBeGreaterThanOrEqual(6);
    expect(Math.abs(ys[5]!)).toBe(0);
  });

  it('follows the latest leaders when nobody is picked, and the picks otherwise', () => {
    const frames = [frame(2025, [entry('a', 1), entry('b', 2)]), frame(2026, [entry('b', 3)])];
    const leaders = trendData(frames, points, 'value', [], 4);
    expect(leaders.leaders).toBe(true);
    expect(leaders.lines.map((l) => [l.id, l.values])).toEqual([['b', [2, 3]]]);
    const picked = trendData(frames, points, 'percentile', ['a', 'zzz'], 4);
    expect(picked.leaders).toBe(false);
    expect(picked.lines.map((l) => [l.id, l.values])).toEqual([['a', [10, null]]]);
    expect(picked.median).toEqual([50, 50]);
  });

  it('spreads end labels apart without leaving the plot', () => {
    const out = spreadEnds([50, 51, 52], 10, 0, 100);
    expect(out[1]! - out[0]!).toBeGreaterThanOrEqual(10);
    expect(out[2]! - out[1]!).toBeGreaterThanOrEqual(10);
    const squeezed = spreadEnds([98, 99], 10, 0, 100);
    expect(Math.max(...squeezed)).toBeLessThanOrEqual(100);
  });
});

describe('builder chart helpers', () => {
  it('fits a least-squares line and refuses degenerate data', () => {
    const fit = leastSquares([
      { x: 0, y: 1 },
      { x: 1, y: 3 },
      { x: 2, y: 5 },
    ]);
    expect(fit?.slope).toBeCloseTo(2);
    expect(fit?.intercept).toBeCloseTo(1);
    expect(fit?.r).toBeCloseTo(1);
    expect(leastSquares([{ x: 0, y: 0 }])).toBeNull();
    expect(
      leastSquares([
        { x: 1, y: 0 },
        { x: 1, y: 1 },
        { x: 1, y: 2 },
      ]),
    ).toBeNull();
  });

  it('clips a line to the plot area', () => {
    const box = { x0: 0, y0: 0, x1: 10, y1: 10 };
    expect(clipSegment({ x: -5, y: 5 }, { x: 15, y: 5 }, box)).toEqual([
      { x: 0, y: 5 },
      { x: 10, y: 5 },
    ]);
    expect(clipSegment({ x: -5, y: 20 }, { x: 15, y: 20 }, box)).toBeNull();
  });

  it('pads extents and copes with a single value', () => {
    expect(padded([0, 10])).toEqual([-0.6, 10.6]);
    expect(padded([])).toEqual([0, 1]);
    const [lo, hi] = padded([5, 5]);
    expect(lo).toBeLessThan(5);
    expect(hi).toBeGreaterThan(5);
  });

  it('gives the first four picks the series colours and the rest ink', () => {
    const paint = focusPaint(['a', 'b', 'c', 'd', 'e'], lightChartTheme);
    expect([...paint.values()]).toEqual([...lightChartTheme.series, lightChartTheme.ink]);
  });

  it('reads the rgb() colours a Lab interpolator returns', () => {
    const scale = percentileScale(lightChartTheme.diverging);
    expect(scale(40)).toMatch(/^rgb\(/);
    expect(contrastRatio(scale(40), '#ffffff')).toBeGreaterThan(1);
    expect(() => contrastRatio('red', '#ffffff')).toThrow(/rgb\(\) colour/);
  });
});
