import { catalog } from '../test/fixtures';
import { effectiveMinToi, readCard, readCompare, writeCard, writeCompare } from './chartState';

const q = (s: string) => new URLSearchParams(s);

describe('card state', () => {
  it('defaults to the newest season, 5-on-5 and the catalog card metrics', () => {
    expect(readCard(q(''), catalog)).toEqual({
      season: 2026,
      situation: '5v5',
      minToi: null,
      player: null,
      metrics: catalog.metrics.card_default,
    });
  });

  it('rejects unknown seasons, situations, metrics and malformed ids', () => {
    const state = readCard(
      q('season=1999&sit=6v3&metrics=bogus,xgf_pct,xgf_pct&player=abc&min=-4'),
      catalog,
    );
    expect(state).toMatchObject({
      season: 2026,
      situation: '5v5',
      player: null,
      metrics: ['xgf_pct'],
      minToi: null,
    });
  });

  it('round-trips through the URL', () => {
    const state = readCard(
      q('season=2025&sit=5v4&player=8478402&metrics=points,pdo&min=80'),
      catalog,
    );
    expect(readCard(writeCard(state), catalog)).toEqual(state);
    expect(writeCard(state).toString()).toBe(
      'season=2025&sit=5v4&min=80&player=8478402&metrics=points%2Cpdo',
    );
  });

  it('keeps an explicitly empty metric list, but not a list of unknown metrics', () => {
    const empty = readCard(q('metrics='), catalog);
    expect(empty.metrics).toEqual([]);
    expect(writeCard(empty).get('metrics')).toBe('');
    expect(readCard(q('metrics=retired_stat'), catalog).metrics).toEqual(
      catalog.metrics.card_default,
    );
  });
});

describe('compare state', () => {
  it('keeps at most three unique players', () => {
    const state = readCompare(q('players=1,2,2,3,4'), catalog);
    expect(state.players).toEqual([1, 2, 3]);
    expect(readCompare(writeCompare(state), catalog)).toEqual(state);
  });
});

it('uses the season suggestion when no minimum is set', () => {
  const state = readCard(q('season=2025&sit=5v4'), catalog);
  expect(effectiveMinToi(state, catalog)).toBe(80);
  expect(effectiveMinToi({ ...state, minToi: 5 }, catalog)).toBe(5);
});
