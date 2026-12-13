import { fireEvent, render, screen } from '@testing-library/react';
import type { MetricDef } from '../api/types';
import { lightChartTheme } from '../theme/chartTheme';
import { expectNoAxeViolations } from '../test/axe';
import { cards, catalog, skaterMetrics } from '../test/fixtures';
import { CompareChart } from './CompareChart';
import {
  axisTitle,
  cardSummary,
  compareSummary,
  compareTitle,
  leaderboardSummary,
  quadrantCaptions,
  scatterSummary,
} from './describe';
import { LeaderboardChart } from './LeaderboardChart';
import { PercentileCard } from './PercentileCard';
import { ScatterChart, type ScatterPoint } from './ScatterChart';

const defs = new Map(skaterMetrics.map((m) => [m.id, m]));
const def = (id: string) => defs.get(id)!;
const context = {
  seasonLabel: '2026–27',
  situationLabel: '5-on-5',
  minToi: 140,
  sources: catalog.seasons[0]!.sources,
};

describe('PercentileCard', () => {
  const data = cards([8478402], ['toi_per_gp', 'goals_per60', 'xgf_per60', 'xga_per60', 'pdo'])
    .cards[0]!;

  it('renders a labelled image with a data summary', async () => {
    const { container } = render(
      <PercentileCard
        id="c"
        card={data}
        context={context}
        metrics={defs}
        width={900}
        theme={lightChartTheme}
      />,
    );
    const img = screen.getByRole('img', { name: 'Connor McDavid, 2026–27 percentile card' });
    expect(img).toHaveAccessibleDescription(/Strongest: PDO \(80th percentile\)/);
    expect(container).toHaveTextContent('Edmonton Oilers centre, 2026–27 regular season, 5-on-5.');
    expect(container).toHaveTextContent(
      'Percentiles among 380 forwards with at least 140 minutes.',
    );
    expect(container).toHaveTextContent('Data: MoneyPuck.com');
    await expectNoAxeViolations(container);
  });

  it('warns when the player is below the ice-time minimum and shows unranked metrics', () => {
    const small = {
      ...data,
      meets_minimum: false,
      metrics: [{ id: 'goals_per60', value: null, percentile: null, peer_median: null }],
    };
    const { container } = render(
      <PercentileCard
        id="c"
        card={small}
        context={context}
        metrics={defs}
        width={360}
        theme={lightChartTheme}
      />,
    );
    expect(container).toHaveTextContent('Below the ice-time minimum');
    expect(container).toHaveTextContent('n/a');
    expect(cardSummary(small, defs)).toBe(
      'Connor McDavid has no ranked metrics for this selection.',
    );
  });
});

describe('CompareChart', () => {
  const data = cards([8478402, 8482116, 8478483], ['goals_per60', 'xgf_per60']).cards;

  it('names players in the title, legend and summary', async () => {
    const { container } = render(
      <CompareChart
        id="k"
        cards={data}
        metricIds={['goals_per60', 'xgf_per60']}
        metrics={defs}
        context={context}
        width={900}
        theme={lightChartTheme}
      />,
    );
    expect(compareTitle(data)).toBe('Connor McDavid, Tim Stützle vs Mitch Marner');
    expect(screen.getByRole('img')).toHaveAccessibleDescription(
      /Mitch Marner ranks highest on 2 of 2/,
    );
    expect(container).toHaveTextContent('Tim Stützle (OTT)');
    await expectNoAxeViolations(container);
  });

  it('summarizes unranked values', () => {
    const unranked = data.map((c) => ({
      ...c,
      metrics: c.metrics.map((m) => ({ ...m, percentile: null })),
    }));
    expect(compareSummary(unranked, ['goals_per60'], defs)).toContain('Connor McDavid unranked');
    expect(compareTitle([])).toBe('Compare players');
  });
});

describe('ScatterChart', () => {
  const points: ScatterPoint[] = [
    {
      id: 'EDM',
      label: 'EDM',
      name: 'Edmonton Oilers',
      detail: 'Pacific',
      x: 3.1,
      y: 2.4,
      xPct: 90,
      yPct: 40,
    },
    {
      id: 'TOR',
      label: 'TOR',
      name: 'Toronto Maple Leafs',
      detail: 'Atlantic',
      x: 2.4,
      y: 2.3,
      xPct: 30,
      yPct: 60,
    },
    {
      id: 'MTL',
      label: 'MTL',
      name: 'Montréal Canadiens',
      detail: 'Atlantic',
      x: 2.7,
      y: 2.9,
      xPct: 50,
      yPct: 10,
    },
  ];
  const props = {
    id: 's',
    title: 'Team expected goals',
    subtitles: ['2026–27, 5-on-5'],
    points,
    xDef: def('xgf_per60'),
    yDef: def('xga_per60'),
    xMedian: 2.7,
    yMedian: 2.4,
    highlight: new Set(['TOR']),
    labelAll: true,
    sources: context.sources,
    width: 900,
    theme: lightChartTheme,
  };

  it('labels axes honestly and draws quadrant captions', async () => {
    const { container } = render(<ScatterChart {...props} />);
    expect(container).toHaveTextContent(
      'Expected goals against per 60 (xGA/60), reversed so better is up',
    );
    expect(container).toHaveTextContent('Better on both');
    expect(container).toHaveTextContent('League median');
    expect(screen.getByRole('img')).toHaveAccessibleDescription(/Best xGF\/60: Edmonton Oilers/);
    await expectNoAxeViolations(container);
  });

  it('moves between points with the keyboard, announces them and toggles highlights', () => {
    const onToggle = vi.fn();
    render(<ScatterChart {...props} onToggleHighlight={onToggle} />);
    const group = screen.getByRole('application', { name: /Interactive points/ });
    fireEvent.keyDown(group, { key: 'ArrowRight' });
    expect(screen.getByRole('status')).toHaveTextContent(
      'Toronto Maple Leafs, Atlantic. xGF/60 2.40, 30th percentile. xGA/60 2.30, 60th percentile. Highlighted.',
    );
    fireEvent.keyDown(group, { key: 'End' });
    expect(screen.getByRole('status')).toHaveTextContent(/^Edmonton Oilers/);
    fireEvent.keyDown(group, { key: 'Enter' });
    expect(onToggle).toHaveBeenCalledWith('EDM');
    fireEvent.keyDown(group, { key: 'ArrowRight' });
    expect(screen.getByRole('status')).toHaveTextContent(/^Toronto/);
    fireEvent.keyDown(group, { key: 'Escape' });
    expect(screen.getByRole('status')).toHaveTextContent('');
  });

  it('describes neutral metrics without quadrant captions', () => {
    expect(quadrantCaptions(def('pdo'), def('xgf_pct'))).toBeNull();
    expect(axisTitle(def('xgf_pct'), 'x')).toBe('Expected goal share (xGF%)');
    expect(scatterSummary([], def('pdo'), def('xgf_pct'))).toBe(
      'No data points match these filters.',
    );
  });
});

describe('LeaderboardChart', () => {
  const rel: MetricDef = def('rel_xgf_pct');
  const rows = [
    { id: '1', name: 'Connor McDavid', detail: 'EDM', value: 8.2 },
    { id: '2', name: 'Tim Stützle', detail: 'OTT', value: 1.5 },
    { id: '3', name: 'Mitch Marner', detail: 'TOR', value: -2.25 },
  ];

  it('ranks rows with signed values and a summary', async () => {
    const { container } = render(
      <LeaderboardChart
        id="l"
        title="Relative xGF%"
        subtitles={['2026–27']}
        rows={rows}
        def={rel}
        sources={context.sources}
        width={420}
        theme={lightChartTheme}
      />,
    );
    expect(container).toHaveTextContent('+8.2%');
    expect(container).toHaveTextContent('-2.3%');
    expect(screen.getByRole('img')).toHaveAccessibleDescription(
      'Highest 3 by Relative expected goal share. First: Connor McDavid, +8.2%. Number 3: Mitch Marner, -2.3%.',
    );
    await expectNoAxeViolations(container);
  });

  it('summarizes empty and ascending boards', () => {
    expect(leaderboardSummary([], rel, false)).toBe('No rows match these filters.');
    expect(leaderboardSummary([...rows].reverse(), rel, true)).toMatch(/^Lowest 3/);
  });
});
