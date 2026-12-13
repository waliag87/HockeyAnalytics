import { catalog } from '../test/fixtures';
import { median, parseFormula, partnerOf, percentileOf, resolveMetric } from './formula';

const defs = catalog.metrics.skater;

describe('formulas', () => {
  it('parses only well-formed op:a:b ids', () => {
    expect(parseFormula('div:goals_per60:points_per60')).toEqual({
      op: 'div',
      a: 'goals_per60',
      b: 'points_per60',
    });
    for (const bad of ['goals_per60', 'pow:a:b', 'div:a', 'div:a:b:c', 'div::b'])
      expect(parseFormula(bad)).toBeNull();
  });

  it('resolves catalog metrics as themselves', () => {
    const m = resolveMetric('goals_per60', defs);
    expect(m?.def.label).toBe(defs.find((d) => d.id === 'goals_per60')?.label);
    expect(m?.operands).toEqual(['goals_per60']);
    expect(m?.compute({ goals_per60: 1.2 })).toBe(1.2);
    expect(resolveMetric('nope', defs)).toBeNull();
    expect(resolveMetric('div:goals_per60:nope', defs)).toBeNull();
  });

  it('builds a ratio with a readable label, unit and polarity', () => {
    const m = resolveMetric('div:goals_per60:points_per60', defs);
    expect(m?.def.short_label).toMatch(/÷/);
    expect(m?.def.category).toBe('custom');
    expect(m?.def.unit).toBe('count');
    // Both operands are higher-is-better, so the ratio has no natural direction.
    expect(m?.def.polarity).toBe('neutral');
    expect(m?.operands).toEqual(['goals_per60', 'points_per60']);
    expect(m?.compute({ goals_per60: 1.5, points_per60: 1 })).toBe(1.5);
    expect(m?.compute({ goals_per60: 1.5, points_per60: 0 })).toBeNull();
    expect(m?.compute({ goals_per60: null, points_per60: 1 })).toBeNull();
  });

  it('keeps units and orientation for differences of like metrics', () => {
    const diff = resolveMetric('sub:xgf_per60:xga_per60', defs);
    expect(diff?.def.unit).toBe('per60');
    // xGF is good, xGA is bad, so xGF − xGA is good.
    expect(diff?.def.polarity).toBe('higher_is_better');
    expect(diff?.compute({ xgf_per60: 3, xga_per60: 2.5 })).toBeCloseTo(0.5);
    const sum = resolveMetric('add:goals_per60:points_per60', defs);
    expect(sum?.def.polarity).toBe('higher_is_better');
  });
});

describe('percentileOf', () => {
  it('uses mid-ranks and orients by polarity', () => {
    const sorted = [1, 2, 2, 3];
    expect(percentileOf(2, sorted, 'higher_is_better')).toBe(50);
    expect(percentileOf(3, sorted, 'higher_is_better')).toBe(87.5);
    expect(percentileOf(3, sorted, 'lower_is_better')).toBe(12.5);
    expect(percentileOf(1, [], 'neutral')).toBeNull();
  });

  it('finds medians', () => {
    expect(median([1, 2, 3])).toBe(2);
    expect(median([1, 2, 3, 4])).toBe(2.5);
    expect(median([])).toBeNull();
  });
});

it('pairs a "for" metric with its "against" partner when the catalog has one', () => {
  const ids = ['xgf_per60', 'xga_per60', 'goals_per60', 'ixg_per60', 'pdo'];
  const some = ids.map((id) => ({ ...defs[0]!, id }));
  expect(partnerOf('xgf_per60', some)).toBe('xga_per60');
  expect(partnerOf('goals_per60', some)).toBe('ixg_per60');
  expect(partnerOf('pdo', some)).toBeNull();
  expect(partnerOf('cf_pct', some)).toBeNull();
});
