import { render, screen } from '@testing-library/react';
import { lightChartTheme } from '../theme/chartTheme';
import { expectNoAxeViolations } from '../test/axe';
import { cards, catalog, skaterMetrics } from '../test/fixtures';
import { CompareChart } from './CompareChart';
import { cardSummary, compareSummary, compareTitle } from './describe';
import { PercentileCard } from './PercentileCard';

const defs = new Map(skaterMetrics.map((m) => [m.id, m]));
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
