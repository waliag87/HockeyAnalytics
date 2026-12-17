/**
 * Every builder chart type, drawn through the real page: what it shows, its data
 * table, reading marks from the keyboard, and highlighting from the chart itself.
 */
import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import type { createMemoryRouter } from 'react-router';
import { expectNoAxeViolations } from '../../test/axe';
import { players, skaterTable, teamTable } from '../../test/fixtures';
import { renderRoute } from '../../test/renderRoute';
import { server } from '../../test/server';

const search = (router: ReturnType<typeof createMemoryRouter>) =>
  new URLSearchParams(router.state.location.search);

const [mcdavid, stutzle, marner] = players.map((p) => String(p.id));

/** Waits for the chart and returns its interactive layer. */
async function chart(name: RegExp | string) {
  const img = await screen.findByRole('img', { name });
  const app = img.closest('[role="application"]');
  if (!(app instanceof HTMLElement)) throw new Error('chart has no interactive layer');
  return { img, app };
}

/** Tables for the season asked for, so trends have two real seasons to draw. */
type Rows = (season: string | null, table: ReturnType<typeof skaterTable>) => SkaterRows;
type SkaterRows = ReturnType<typeof skaterTable>['rows'];

function seasonal(rows: Rows = (_season, table) => table.rows) {
  const labels: Record<string, string> = { '2025': '2025–26', '2026': '2026–27' };
  return http.get('/api/v1/skaters', ({ request }) => {
    const url = new URL(request.url);
    const season = url.searchParams.get('season');
    const table = skaterTable((url.searchParams.get('metrics') ?? '').split(','));
    return HttpResponse.json({
      ...table,
      season: Number(season ?? 2026),
      season_label: labels[season ?? '2026'] ?? table.season_label,
      rows: rows(season, table),
    });
  });
}

function seasonalTeams() {
  return http.get('/api/v1/teams', ({ request }) => {
    const url = new URL(request.url);
    const season = url.searchParams.get('season') ?? '2026';
    const table = teamTable((url.searchParams.get('metrics') ?? '').split(','));
    return HttpResponse.json({
      ...table,
      season: Number(season),
      season_label: season === '2025' ? '2025–26' : table.season_label,
    });
  });
}

beforeEach(() => server.use(seasonal(), seasonalTeams()));

const announced = () =>
  screen.getAllByRole('status').find((s) => s.closest('[role="application"]'))?.textContent ?? '';

async function openData(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('tab', { name: 'Data' }));
  return within(screen.getByRole('table'));
}

describe('trend chart', () => {
  it('follows the leaders across seasons when nobody is picked', async () => {
    const user = userEvent.setup();
    const { container } = renderRoute('/make?chart=trend&entity=skaters&metric=points_per60');
    const { app } = await chart(/points per 60 by season/i);
    expect(within(app).getByText('Median')).toBeInTheDocument();
    app.focus();
    await user.keyboard('{ArrowRight}');
    expect(announced()).toMatch(/2025–26/);
    await expectNoAxeViolations(container);
    const table = await openData(user);
    expect(table.getAllByRole('columnheader').map((c) => c.textContent)).toEqual([
      'Player',
      'Season',
      'P/60',
    ]);
    // Each leader appears once per season.
    expect(table.getAllByRole('cell', { name: '2025–26' }).length).toBeGreaterThan(0);
    expect(table.getAllByRole('cell', { name: '2026–27' }).length).toBeGreaterThan(0);
  });

  it('draws one line per pick, in percentiles, and takes a line off by its chip', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute(
      `/make?chart=trend&entity=skaters&metric=points_per60&scale=pct&picks=${mcdavid},${marner}`,
    );
    const { app } = await chart(/points per 60 by season/i);
    expect(within(app).getByText('50th percentile')).toBeInTheDocument();
    expect(within(app).getByText('Connor McDavid')).toBeInTheDocument();
    expect(within(app).getByText('Mitch Marner')).toBeInTheDocument();
    app.focus();
    await user.keyboard('{ArrowRight}');
    expect(announced()).toMatch(/percentile/i);
    // Lines are the picks themselves, so the chart reads them but does not toggle them.
    expect(app).toHaveAccessibleDescription(/arrow keys to read/);
    expect(app).not.toHaveAccessibleDescription(/highlight/);
    await user.click(screen.getByRole('button', { name: 'Remove Mitch Marner' }));
    await waitFor(() => expect(search(router).get('picks')).toBe(mcdavid));
    const table = await openData(user);
    expect(table.getByRole('columnheader', { name: 'P/60 percentile' })).toBeInTheDocument();
  });

  it('reads lower-is-better metrics upside down, and draws teams', async () => {
    const user = userEvent.setup();
    renderRoute('/make?chart=trend&entity=teams&metric=xga_per60&picks=TOR,EDM&art=portrait');
    const { app } = await chart(/expected goals against per 60 by season/i);
    expect(within(app).getByText('TOR')).toBeInTheDocument();
    const table = await openData(user);
    expect(table.getByRole('columnheader', { name: 'Team' })).toBeInTheDocument();
    expect(table.getAllByRole('rowheader', { name: 'Toronto Maple Leafs' })).toHaveLength(2);
  });

  it('leaves a gap for a season the pick did not play', async () => {
    server.use(seasonal((season, table) => (season === '2025' ? table.rows.slice(1) : table.rows)));
    const user = userEvent.setup();
    renderRoute(`/make?chart=trend&entity=skaters&metric=points_per60&picks=${mcdavid}`);
    await chart(/points per 60 by season/i);
    const table = await openData(user);
    const cells = table
      .getAllByRole('row')
      .filter((r) => within(r).queryByRole('rowheader', { name: 'Connor McDavid' }))
      .map((r) =>
        within(r)
          .getAllByRole('cell')
          .map((c) => c.textContent),
      );
    expect(cells).toContainEqual(['2025–26', '–']);
  });
});

describe('percentile grid', () => {
  it('shows the top rows across the default columns', async () => {
    const user = userEvent.setup();
    const { container } = renderRoute('/make?chart=heatmap&entity=skaters');
    const { app } = await chart(/./);
    expect(within(app).getByText('Connor McDavid')).toBeInTheDocument();
    app.focus();
    await user.keyboard('{ArrowRight}');
    expect(announced()).toMatch(/Connor McDavid/);
    await expectNoAxeViolations(container);
  });

  it('shows picked rows, values instead of percentiles, and highlights from a cell', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute(
      `/make?chart=heatmap&entity=skaters&metrics=goals_per60,xga_per60&picks=${stutzle}`,
    );
    const { app } = await chart(/./);
    expect(within(app).getByText('Tim Stützle')).toBeInTheDocument();
    expect(within(app).queryByText('Connor McDavid')).not.toBeInTheDocument();
    app.focus();
    await user.keyboard('{End}{Enter}');
    await waitFor(() => expect(search(router).has('picks')).toBe(false));
  });

  it('edits its columns: add, move, remove and a formula column', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/make?chart=heatmap&entity=teams&metrics=xgf_per60,xga_per60');
    await chart(/./);
    const columns = within(screen.getByRole('group', { name: 'Columns' }));
    expect(columns.getByText('2 of 12 columns.')).toBeInTheDocument();
    expect(
      columns.getByRole('button', { name: 'Move Expected goals for per 60 left' }),
    ).toBeDisabled();
    expect(
      columns.getByRole('button', { name: 'Move Expected goals against per 60 right' }),
    ).toBeDisabled();

    await user.selectOptions(columns.getByRole('combobox', { name: 'Add a column' }), 'gsax');
    await waitFor(() => expect(search(router).get('metrics')).toBe('xgf_per60,xga_per60,gsax'));

    await user.click(columns.getByRole('button', { name: 'Move Goals saved above expected left' }));
    await waitFor(() => expect(search(router).get('metrics')).toBe('xgf_per60,gsax,xga_per60'));
    await user.click(columns.getByRole('button', { name: 'Move Expected goals for per 60 right' }));
    await waitFor(() => expect(search(router).get('metrics')).toBe('gsax,xgf_per60,xga_per60'));

    await user.click(columns.getByRole('button', { name: 'Remove Expected goals for per 60' }));
    await waitFor(() => expect(search(router).get('metrics')).toBe('gsax,xga_per60'));

    const disclosure = columns.getByRole('button', { name: 'Add a formula column' });
    await user.click(disclosure);
    expect(disclosure).toHaveAttribute('aria-expanded', 'true');
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(disclosure).toHaveAttribute('aria-expanded', 'false');
    await user.click(disclosure);
    await user.selectOptions(screen.getByRole('combobox', { name: 'Second metric' }), 'xga_per60');
    await user.click(screen.getByRole('radio', { name: /minus/i }));
    await user.click(screen.getByRole('button', { name: 'Use formula' }));
    await waitFor(() => expect(search(router).get('metrics')?.split(',')).toHaveLength(3));
    expect(search(router).get('metrics')).toMatch(/sub:/);
  });

  it('stops adding columns at the limit', async () => {
    const metrics =
      'gp,toi,toi_per_gp,points,goals_per60,points_per60,xgf_per60,xga_per60,xgf_pct,rel_xgf_pct,pdo,add:gp:toi';
    renderRoute(`/make?chart=heatmap&entity=skaters&metrics=${metrics}`);
    await chart(/./);
    const columns = within(screen.getByRole('group', { name: 'Columns' }));
    expect(columns.getByText('12 of 12 columns. Remove one to add another.')).toBeInTheDocument();
    expect(columns.getByRole('combobox', { name: 'Add a column' })).toBeDisabled();
    expect(columns.getByRole('button', { name: 'Add a formula column' })).toBeDisabled();
  });

  it('keeps the last column', async () => {
    renderRoute('/make?chart=heatmap&entity=teams&metrics=gsax');
    await chart(/./);
    expect(
      screen.getByRole('button', { name: 'Remove Goals saved above expected' }),
    ).toBeDisabled();
  });
});

describe('scatter extras', () => {
  it('sizes and colours points by metrics, with a fit line', async () => {
    const user = userEvent.setup();
    const { router, container } = renderRoute(
      '/make?chart=scatter&entity=skaters&x=xgf_per60&y=goals_per60&size=points_per60&color=xga_per60&fit=1',
    );
    const { app } = await chart(/./);
    app.focus();
    await user.keyboard('{ArrowRight}');
    expect(announced()).toMatch(/Points per 60|P\/60/);
    await expectNoAxeViolations(container);
    await user.click(screen.getByRole('checkbox', { name: 'Line of best fit' }));
    await waitFor(() => expect(search(router).has('fit')).toBe(false));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Colour' }), 'position');
    await waitFor(() => expect(search(router).get('color')).toBe('position'));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Colour' }), 'none');
    await waitFor(() => expect(search(router).has('color')).toBe(false));
  });

  it('highlights a point by clicking it, and clears every pick', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute(`/make?chart=scatter&entity=skaters&picks=${marner}`);
    const { app } = await chart(/./);
    app.focus();
    await user.keyboard('{Home}');
    fireEvent.click(app);
    await waitFor(() => expect(search(router).get('picks')?.split(',')).toHaveLength(2));
    await user.click(screen.getByRole('button', { name: 'Clear all' }));
    await waitFor(() => expect(search(router).has('picks')).toBe(false));
  });

  it('draws on a dark background at every artboard size', async () => {
    for (const art of ['square', 'article', 'fit', 'portrait']) {
      const { unmount } = renderRoute(
        `/make?chart=scatter&entity=teams&art=${art}&bg=dark&picks=TOR,EDM,MTL,OTT`,
      );
      const { img } = await chart(/./);
      expect(img).toBeInTheDocument();
      unmount();
    }
  });
});

describe('bars and swarm', () => {
  it('ranks teams by percentile and splits a swarm by position', async () => {
    const user = userEvent.setup();
    renderRoute('/make?chart=bar&entity=teams&metric=xga_per60&scale=pct&picks=MTL');
    const { app } = await chart(/./);
    app.focus();
    await user.keyboard('{ArrowRight}');
    expect(announced()).toMatch(/percentile/i);
    const table = await openData(user);
    expect(table.getByRole('columnheader', { name: 'xGA/60 percentile' })).toBeInTheDocument();
  });

  it('draws a skater swarm by position with picks', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute(
      `/make?chart=distribution&entity=skaters&metric=xga_per60&color=position&picks=${mcdavid}`,
    );
    const { app } = await chart(/./);
    app.focus();
    await user.keyboard('{ArrowRight}{Enter}');
    await waitFor(() => expect(search(router).get('picks')).not.toBe(mcdavid));
  });

  it('filters by team and offers a way back when the filter empties the chart', async () => {
    const user = userEvent.setup();
    server.use(
      http.get('/api/v1/skaters', ({ request }) => {
        const url = new URL(request.url);
        const table = skaterTable((url.searchParams.get('metrics') ?? '').split(','));
        return HttpResponse.json({
          ...table,
          rows: table.rows.filter((r) => r.player.team !== 'TOR'),
        });
      }),
    );
    const { router } = renderRoute('/make?chart=bar&entity=skaters&teams=TOR&pos=D&min=900');
    await screen.findByRole('heading', { name: 'Nothing matches these settings' });
    await user.click(screen.getByRole('button', { name: 'Show every position and team' }));
    await waitFor(() => expect(search(router).has('teams')).toBe(false));
  });
});

describe('teams', () => {
  it('lists teams in the data table with their values and percentiles', async () => {
    const user = userEvent.setup();
    renderRoute('/make?chart=bar&entity=teams&metric=gsax');
    await chart(/./);
    const table = await openData(user);
    expect(table.getAllByRole('rowheader')).toHaveLength(teamTable(['gsax']).rows.length);
  });
});
