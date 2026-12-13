import { catalog } from '../test/fixtures';
import {
  effectiveMinToi,
  readCard,
  readCompare,
  readLeaderboard,
  readScatter,
  writeCard,
  writeCompare,
  writeLeaderboard,
  writeScatter,
} from './chartState';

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

describe('scatter state', () => {
  it('defaults to the classic team xGF/60 versus xGA/60 plot', () => {
    expect(readScatter(q(''), catalog)).toMatchObject({
      entity: 'teams',
      x: 'xgf_per60',
      y: 'xga_per60',
      position: 'all',
    });
  });

  it('validates metrics against the entity', () => {
    const state = readScatter(q('entity=teams&x=gsax&y=rel_xgf_pct&pos=D'), catalog);
    expect(state).toMatchObject({ x: 'gsax', y: 'xga_per60', position: 'all' });
    const skaters = readScatter(q('entity=skaters&x=rel_xgf_pct&pos=D&hl=1,1,2'), catalog);
    expect(skaters).toMatchObject({ x: 'rel_xgf_pct', position: 'D', highlight: ['1', '2'] });
    expect(readScatter(writeScatter(skaters), catalog)).toEqual(skaters);
  });
});

describe('leaderboard state', () => {
  it('validates team, size and order', () => {
    const state = readLeaderboard(q('team=XXX&n=7&order=sideways'), catalog);
    expect(state).toMatchObject({
      entity: 'skaters',
      metric: 'points_per60',
      team: null,
      count: 15,
      order: 'desc',
    });
    const valid = readLeaderboard(q('team=TOR&n=25&order=asc&pos=F&metric=goals_per60'), catalog);
    expect(valid).toMatchObject({ team: 'TOR', count: 25, order: 'asc', position: 'F' });
    expect(readLeaderboard(writeLeaderboard(valid), catalog)).toEqual(valid);
  });

  it('drops skater-only filters for teams', () => {
    const state = readLeaderboard(q('entity=teams&team=TOR&pos=D'), catalog);
    expect(state).toMatchObject({
      entity: 'teams',
      metric: 'xgf_pct',
      team: null,
      position: 'all',
    });
    expect(writeLeaderboard(state).has('team')).toBe(false);
  });
});

it('uses the season suggestion when no minimum is set', () => {
  const state = readCard(q('season=2025&sit=5v4'), catalog);
  expect(effectiveMinToi(state, catalog)).toBe(80);
  expect(effectiveMinToi({ ...state, minToi: 5 }, catalog)).toBe(5);
});
