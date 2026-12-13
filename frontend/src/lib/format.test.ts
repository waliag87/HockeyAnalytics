import type { MetricDef } from '../api/types';
import { formatClock, formatPercentile, formatValue, ordinal, unitLabel } from './format';

const metric = (overrides: Partial<MetricDef>): MetricDef => ({
  id: 'x',
  label: 'X',
  short_label: 'X',
  description: '',
  category: 'scoring',
  category_label: 'Scoring',
  unit: 'count',
  polarity: 'higher_is_better',
  precision: 0,
  ...overrides,
});

describe('formatValue', () => {
  it('formats each unit', () => {
    expect(formatValue(1234, metric({ unit: 'count' }))).toBe('1,234');
    expect(formatValue(2.345, metric({ unit: 'per60', precision: 2 }))).toBe('2.35');
    expect(formatValue(54.21, metric({ unit: 'percent', precision: 1 }))).toBe('54.2%');
    expect(formatValue(17.55, metric({ unit: 'minutes', precision: 1 }))).toBe('17:33');
    expect(formatValue(1200.4, metric({ unit: 'minutes', precision: 0 }))).toBe('1,200');
  });

  it('signs differential metrics', () => {
    expect(formatValue(3.21, metric({ id: 'rel_xgf_pct', unit: 'percent', precision: 1 }))).toBe(
      '+3.2%',
    );
    expect(formatValue(-0.5, metric({ id: 'gsax', precision: 1 }))).toBe('\u22120.5');
    expect(formatValue(0, metric({ id: 'gsax', precision: 1 }))).toBe('0.0');
  });

  it('renders missing values as an en dash', () => {
    expect(formatValue(null, metric({}))).toBe('–');
    expect(formatValue(undefined, metric({}))).toBe('–');
    expect(formatValue(Number.NaN, metric({}))).toBe('–');
  });
});

describe('formatClock', () => {
  it('pads seconds', () => {
    expect(formatClock(5.05)).toBe('5:03');
    expect(formatClock(20)).toBe('20:00');
    expect(formatClock(0.999)).toBe('1:00');
  });
});

describe('ordinal', () => {
  it.each([
    [1, '1st'],
    [2, '2nd'],
    [3, '3rd'],
    [4, '4th'],
    [11, '11th'],
    [12, '12th'],
    [13, '13th'],
    [21, '21st'],
    [22, '22nd'],
    [99, '99th'],
    [100, '100th'],
    [101, '101st'],
    [111, '111th'],
    [0, '0th'],
  ])('%i → %s', (n, expected) => expect(ordinal(n)).toBe(expected));
});

it('formats percentiles as whole numbers', () => {
  expect(formatPercentile(94.6)).toBe('95');
  expect(formatPercentile(null)).toBe('–');
});

it('names units for assistive technology', () => {
  expect(unitLabel(metric({ unit: 'per60' }))).toBe('per 60 minutes');
  expect(unitLabel(metric({ unit: 'minutes', precision: 1 }))).toBe('minutes per game');
  expect(unitLabel(metric({ unit: 'minutes', precision: 0 }))).toBe('minutes');
  expect(unitLabel(metric({ unit: 'percent' }))).toBe('');
});
