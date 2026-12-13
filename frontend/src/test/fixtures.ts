/** Small, realistic API responses for component tests. */
import type { Cards, Catalog, MetricDef, SkaterTable, TeamTable } from '../api/types';

const m = (
  id: string,
  label: string,
  short_label: string,
  unit: MetricDef['unit'],
  polarity: MetricDef['polarity'],
  precision: number,
  category = 'expected_goals',
  category_label = 'Expected goals',
): MetricDef => ({
  id,
  label,
  short_label,
  description: `${label} description.`,
  category,
  category_label,
  unit,
  polarity,
  precision,
});

export const skaterMetrics: MetricDef[] = [
  m('gp', 'Games played', 'GP', 'count', 'neutral', 0, 'usage', 'Usage'),
  m('toi', 'Time on ice', 'TOI', 'minutes', 'neutral', 0, 'usage', 'Usage'),
  m(
    'toi_per_gp',
    'Time on ice per game',
    'TOI/GP',
    'minutes',
    'higher_is_better',
    1,
    'usage',
    'Usage',
  ),
  m('points', 'Points', 'P', 'count', 'higher_is_better', 0, 'scoring', 'Scoring'),
  m('goals_per60', 'Goals per 60', 'G/60', 'per60', 'higher_is_better', 2, 'scoring', 'Scoring'),
  m('points_per60', 'Points per 60', 'P/60', 'per60', 'higher_is_better', 2, 'scoring', 'Scoring'),
  m('xgf_per60', 'Expected goals for per 60', 'xGF/60', 'per60', 'higher_is_better', 2),
  m('xga_per60', 'Expected goals against per 60', 'xGA/60', 'per60', 'lower_is_better', 2),
  m('xgf_pct', 'Expected goal share', 'xGF%', 'percent', 'higher_is_better', 1),
  m('rel_xgf_pct', 'Relative expected goal share', 'Rel xGF%', 'percent', 'higher_is_better', 1),
  m('pdo', 'PDO', 'PDO', 'percent', 'neutral', 1, 'results', 'Results'),
];

export const teamMetrics: MetricDef[] = [
  m('points', 'Standings points', 'PTS', 'count', 'higher_is_better', 0, 'results', 'Results'),
  m('xgf_per60', 'Expected goals for per 60', 'xGF/60', 'per60', 'higher_is_better', 2),
  m('xga_per60', 'Expected goals against per 60', 'xGA/60', 'per60', 'lower_is_better', 2),
  m('xgf_pct', 'Expected goal share', 'xGF%', 'percent', 'higher_is_better', 1),
  m(
    'gsax',
    'Goals saved above expected',
    'GSAx',
    'count',
    'higher_is_better',
    1,
    'goaltending',
    'Goaltending',
  ),
];

const sources = [{ name: 'MoneyPuck.com', url: 'https://moneypuck.com/data.htm' }];

export const catalog: Catalog = {
  updated_at: '2026-12-13T00:00:00Z',
  seasons: [
    {
      id: 2026,
      label: '2026–27',
      generated_at: '2026-12-13T00:00:00Z',
      situations: ['5v5', 'all', '5v4', '4v5'],
      sources,
      skaters: 800,
      suggested_min_toi: { '5v5': 140, all: 190, '5v4': 30, '4v5': 20 },
    },
    {
      id: 2025,
      label: '2025–26',
      generated_at: '2026-06-01T00:00:00Z',
      situations: ['5v5', 'all', '5v4', '4v5'],
      sources,
      skaters: 940,
      suggested_min_toi: { '5v5': 430, all: 560, '5v4': 80, '4v5': 70 },
    },
  ],
  situations: [
    { id: '5v5', label: '5-on-5' },
    { id: 'all', label: 'All situations' },
    { id: '5v4', label: '5-on-4 power play' },
    { id: '4v5', label: '4-on-5 penalty kill' },
  ],
  metrics: {
    skater: skaterMetrics,
    team: teamMetrics,
    card_default: ['toi_per_gp', 'goals_per60', 'xgf_per60', 'xga_per60', 'rel_xgf_pct'],
  },
  teams: [
    { code: 'EDM', name: 'Edmonton Oilers', conference: 'Western', division: 'Pacific' },
    { code: 'TOR', name: 'Toronto Maple Leafs', conference: 'Eastern', division: 'Atlantic' },
    { code: 'MTL', name: 'Montréal Canadiens', conference: 'Eastern', division: 'Atlantic' },
    { code: 'OTT', name: 'Ottawa Senators', conference: 'Eastern', division: 'Atlantic' },
  ],
};

export const players = [
  { id: 8478402, name: 'Connor McDavid', team: 'EDM', position: 'C' as const },
  { id: 8482116, name: 'Tim Stützle', team: 'OTT', position: 'C' as const },
  { id: 8478483, name: 'Mitch Marner', team: 'TOR', position: 'R' as const },
  { id: 8481540, name: 'Cole Caufield', team: 'MTL', position: 'R' as const },
];

export function skaterTable(metrics: string[]): SkaterTable {
  return {
    season: 2026,
    season_label: '2026–27',
    situation: '5v5',
    situation_label: '5-on-5',
    metrics,
    population: 4,
    min_toi: 140,
    sources,
    league: Object.fromEntries(
      metrics.map((id) => [id, { count: 4, mean: 2, median: 2, min: 1, max: 3 }]),
    ),
    rows: players.map((player, i) => ({
      player,
      values: Object.fromEntries(metrics.map((id) => [id, 3 - i * 0.5])),
      percentiles: Object.fromEntries(metrics.map((id) => [id, 87.5 - i * 25])),
    })),
  };
}

export function teamTable(metrics: string[]): TeamTable {
  return {
    season: 2026,
    season_label: '2026–27',
    situation: '5v5',
    situation_label: '5-on-5',
    metrics,
    population: 4,
    sources,
    league: Object.fromEntries(
      metrics.map((id) => [id, { count: 4, mean: 2.5, median: 2.5, min: 2, max: 3 }]),
    ),
    rows: catalog.teams.map((team, i) => ({
      team,
      values: Object.fromEntries(metrics.map((id, j) => [id, 2 + ((i + j) % 4) * 0.3])),
      percentiles: Object.fromEntries(metrics.map((id) => [id, 12.5 + i * 25])),
    })),
  };
}

export function cards(ids: number[], metrics: string[]): Cards {
  return {
    season: 2026,
    season_label: '2026–27',
    situation: '5v5',
    situation_label: '5-on-5',
    min_toi: 140,
    sources,
    cards: ids.map((id, i) => {
      const player = players.find((p) => p.id === id) ?? players[0]!;
      return {
        player,
        team_name: catalog.teams.find((t) => t.code === player.team)?.name ?? player.team,
        games_played: 30,
        toi_minutes: 520.4,
        peer_group: 'forward' as const,
        peer_group_label: 'forwards',
        peers: 380,
        meets_minimum: true,
        metrics: metrics.map((mid, j) => ({
          id: mid,
          value: 1 + j * 0.1 + i,
          percentile: Math.min(99, 20 + j * 15 + i * 7),
          peer_median: 1.2,
        })),
      };
    }),
  };
}
