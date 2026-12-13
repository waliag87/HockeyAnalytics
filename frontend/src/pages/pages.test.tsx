import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { expectNoAxeViolations } from '../test/axe';
import { renderRoute } from '../test/renderRoute';
import { skaterTable } from '../test/fixtures';
import { server } from '../test/server';

const search = (router: ReturnType<typeof renderRoute>['router']) =>
  new URLSearchParams(router.state.location.search);

describe('home page', () => {
  it('leads with the promise and a live chart, and links to templates', async () => {
    const { container } = renderRoute('/');
    expect(
      screen.getByRole('heading', {
        level: 1,
        name: 'Chart any NHL player or team in under a minute.',
      }),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole('img', { name: /Who controls play at 5-on-5/ }),
    ).toBeInTheDocument();
    const tiles = within(screen.getByRole('region', { name: 'Start from a template' }));
    for (const name of [/Player card/, /Who controls play/, /Leaderboard/, /Team grid/])
      expect(tiles.getByRole('link', { name })).toBeInTheDocument();
    const hero = within(screen.getByRole('region', { name: /Chart any NHL player/ }));
    expect(hero.getByRole('link', { name: 'Make a chart' })).toHaveAttribute('href', '/make');
    expect(document.title).toBe('Iceplot');
    await expectNoAxeViolations(container);
  });
});

describe('player card studio', () => {
  it('opens on the points leader with a canonical, shareable URL', async () => {
    const { router, container } = renderRoute('/studio/card');
    expect(
      await screen.findByRole('img', { name: 'Connor McDavid, 2026–27 percentile card' }),
    ).toBeInTheDocument();
    await waitFor(() => expect(search(router).get('player')).toBe('8478402'));
    expect(search(router).get('season')).toBe('2026');
    expect(search(router).get('sit')).toBe('5v5');
    expect(router.state.location.search).toContain('metrics=toi_per_gp,goals_per60');
    expect(document.title).toBe('Connor McDavid percentile card | Iceplot');
    await expectNoAxeViolations(container);
  });

  it('offers the card as a data table', async () => {
    const user = userEvent.setup();
    renderRoute('/studio/card?season=2026&player=8478402');
    await screen.findByRole('img', { name: /Connor McDavid/ });
    await user.click(screen.getByRole('tab', { name: 'Data' }));
    const table = within(screen.getByRole('table', { name: 'Connor McDavid, 2026–27, 5-on-5' }));
    expect(table.getByRole('columnheader', { name: 'Median forward' })).toBeInTheDocument();
    expect(table.getByRole('rowheader', { name: 'Time on ice per game' })).toBeInTheDocument();
  });

  it('switches player through the search box', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/studio/card?season=2026&player=8478402');
    await screen.findByRole('img', { name: /Connor McDavid/ });
    const field = screen.getByRole('combobox', { name: 'Player' });
    expect(field).toHaveValue('Connor McDavid');
    // Focus selects the name, so typing replaces it.
    await user.type(field, 'stut');
    await user.click(await screen.findByRole('option', { name: /Tim Stützle/ }));
    await waitFor(() => expect(search(router).get('player')).toBe('8482116'));
    expect(
      await screen.findByRole('img', { name: 'Tim Stützle, 2026–27 percentile card' }),
    ).toBeInTheDocument();
    await user.tab();
    expect(field).toHaveValue('Tim Stützle');
  });

  it('applies and resets a custom ice-time minimum', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/studio/card?season=2026&player=8478402');
    const input = await screen.findByRole('spinbutton', { name: 'Minimum ice time' });
    expect(input).toHaveValue(140);
    await user.clear(input);
    await user.type(input, '300');
    await waitFor(() => expect(search(router).get('min')).toBe('300'));
    await user.click(await screen.findByRole('button', { name: 'Use 140 minutes' }));
    await waitFor(() => expect(search(router).has('min')).toBe(false));
    await waitFor(() => expect(input).toHaveValue(140));
    // The restored value must not be re-committed as a custom minimum.
    await new Promise((resolve) => setTimeout(resolve, 500));
    expect(search(router).has('min')).toBe(false);
  });

  it('clears the custom minimum when the season changes', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/studio/card?season=2026&player=8478402&min=50');
    await user.selectOptions(await screen.findByRole('combobox', { name: 'Season' }), '2025');
    await waitFor(() => expect(search(router).get('season')).toBe('2025'));
    expect(search(router).has('min')).toBe(false);
    expect(screen.getByRole('spinbutton', { name: 'Minimum ice time' })).toHaveValue(430);
  });

  it('asks for a metric when none is ticked', async () => {
    const user = userEvent.setup();
    renderRoute('/studio/card?season=2026&player=8478402&metrics=points');
    await screen.findByRole('img', { name: /Connor McDavid/ });
    await user.click(screen.getByRole('checkbox', { name: /^Points \(P\)/ }));
    expect(screen.getByRole('heading', { name: 'Choose at least one metric' })).toBeInTheDocument();
  });

  it('explains when the player has no record', async () => {
    server.use(
      http.get('/api/v1/skaters/cards', () =>
        HttpResponse.json(
          { title: 'Not found', status: 404, detail: 'Player 1 has no 5-on-5 record in 2026–27.' },
          { status: 404 },
        ),
      ),
    );
    renderRoute('/studio/card?season=2026&player=1');
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Nothing to show for this selection');
    expect(alert).toHaveTextContent('Player 1 has no 5-on-5 record in 2026–27.');
  });
});

describe('compare studio', () => {
  it('starts with the top two scorers and manages the list', async () => {
    const user = userEvent.setup();
    const { router, container } = renderRoute('/studio/compare');
    await waitFor(() => expect(search(router).get('players')).toBe('8478402,8482116'));
    expect(
      await screen.findByRole('img', { name: 'Connor McDavid vs Tim Stützle, 2026–27' }),
    ).toBeInTheDocument();
    const chosen = within(screen.getByRole('list', { name: 'Players being compared' }));
    expect(chosen.getAllByRole('listitem')).toHaveLength(2);
    await expectNoAxeViolations(container);

    await user.type(screen.getByRole('combobox', { name: 'Add a player' }), 'marn');
    await user.click(await screen.findByRole('option', { name: /Mitch Marner/ }));
    await waitFor(() => expect(search(router).get('players')).toBe('8478402,8482116,8478483'));
    expect(screen.getByRole('combobox', { name: 'Add a player' })).toBeDisabled();
    expect(screen.getByText(/You are comparing the maximum of 3/)).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Remove Tim Stützle' }));
    await waitFor(() => expect(search(router).get('players')).toBe('8478402,8478483'));
    expect(
      await screen.findByRole('img', { name: 'Connor McDavid vs Mitch Marner, 2026–27' }),
    ).toBeInTheDocument();
  });

  it('offers a data table with each player’s values and percentiles', async () => {
    const user = userEvent.setup();
    renderRoute('/studio/compare?season=2026&players=8478402,8478483&metrics=xgf_pct');
    await screen.findByRole('img', { name: /Connor McDavid vs Mitch Marner/ });
    await user.click(screen.getByRole('tab', { name: 'Data' }));
    const table = screen.getByRole('table', { name: /Connor McDavid vs Mitch Marner/ });
    expect(
      within(table).getByRole('columnheader', { name: 'Mitch Marner percentile' }),
    ).toBeInTheDocument();
    expect(
      within(table).getByRole('rowheader', { name: 'Expected goal share' }),
    ).toBeInTheDocument();
  });
});

describe('chart builder', () => {
  it('opens on a gallery of templates', async () => {
    const { container } = renderRoute('/make');
    expect(
      await screen.findByRole('heading', { level: 1, name: 'Make a chart' }),
    ).toBeInTheDocument();
    for (const group of ['Players', 'Teams', 'League'])
      expect(screen.getByRole('heading', { level: 2, name: group })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: /Start from scratch/ })).toHaveAttribute(
      'href',
      '/make?chart=scatter',
    );
    expect(document.title).toBe('Make a chart | Iceplot');
    await expectNoAxeViolations(container);
  });

  it('opens the settings as a sheet on small screens and returns focus on close', async () => {
    const user = userEvent.setup();
    renderRoute('/make?chart=bar&entity=teams&metric=xga_per60');
    const edit = await screen.findByRole('button', { name: 'Edit chart' });
    expect(edit).toHaveAttribute('aria-expanded', 'false');
    expect(document.activeElement).not.toBe(screen.getByRole('button', { name: 'Done' }));
    await user.click(edit);
    await waitFor(() => expect(screen.getByRole('button', { name: 'Done' })).toHaveFocus());
    expect(screen.getByRole('complementary', { name: 'Chart settings' })).toHaveAttribute(
      'data-open',
    );
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.getByRole('button', { name: 'Edit chart' })).toHaveFocus());
    expect(screen.getByRole('button', { name: 'Edit chart' })).toHaveAttribute(
      'aria-expanded',
      'false',
    );
  });

  it('plots teams on a scatter and focuses a chosen team', async () => {
    const user = userEvent.setup();
    const { router, container } = renderRoute(
      '/make?chart=scatter&entity=teams&x=xgf_per60&y=xga_per60',
    );
    expect(
      await screen.findByRole('img', { name: 'Expected goals for vs against per 60' }),
    ).toBeInTheDocument();
    expect(screen.queryByRole('spinbutton', { name: 'Minimum ice time' })).not.toBeInTheDocument();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Add a team' }), 'TOR');
    await waitFor(() => expect(search(router).get('picks')).toBe('TOR'));
    expect(screen.getByRole('button', { name: 'Remove Toronto Maple Leafs' })).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Swap X and Y' }));
    await waitFor(() => expect(search(router).get('x')).toBe('xga_per60'));
    expect(search(router).get('y')).toBe('xgf_per60');
    await expectNoAxeViolations(container);
  });

  it('switches chart type and keeps the metric', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/make?chart=bar&entity=skaters&metric=points_per60');
    expect(await screen.findByRole('img', { name: /leaders/ })).toBeInTheDocument();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Order' }), 'asc');
    await waitFor(() => expect(search(router).get('order')).toBe('asc'));
    expect(await screen.findByRole('img', { name: /^Lowest/ })).toBeInTheDocument();
    await user.click(screen.getByRole('radio', { name: 'Swarm' }));
    await waitFor(() => expect(search(router).get('chart')).toBe('distribution'));
    expect(search(router).get('metric')).toBe('points_per60');
    expect(await screen.findByRole('img', { name: /across all skaters/ })).toBeInTheDocument();
  });

  it('lists every plotted row in the data tab', async () => {
    const user = userEvent.setup();
    renderRoute('/make?chart=bar&entity=skaters&metric=points_per60');
    await screen.findByRole('img', { name: /leaders/ });
    await user.click(screen.getByRole('tab', { name: 'Data' }));
    const table = within(screen.getByRole('table'));
    expect(table.getAllByRole('rowheader').map((c) => c.textContent)).toEqual([
      'Connor McDavid',
      'Tim Stützle',
      'Mitch Marner',
      'Cole Caufield',
    ]);
  });

  it('uses a typed title and drops it when cleared', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/make?chart=bar&entity=skaters&metric=points_per60');
    await screen.findByRole('img', { name: /leaders/ });
    const field = screen.getByRole('textbox', { name: 'Title' });
    await user.type(field, 'Who scores most{Enter}');
    await waitFor(() => expect(search(router).get('title')).toBe('Who scores most'));
    expect(await screen.findByRole('img', { name: /Who scores most/ })).toBeInTheDocument();
    expect(document.title).toBe('Who scores most | Iceplot');
    await user.clear(screen.getByRole('textbox', { name: 'Title' }));
    await user.tab();
    await waitFor(() => expect(search(router).has('title')).toBe(false));
  });

  it('plots a formula the reader builds from two metrics', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/make?chart=bar&entity=skaters&metric=points_per60');
    await screen.findByRole('img', { name: /leaders/ });
    await user.click(screen.getByRole('button', { name: 'Combine two metrics for metric' }));
    await user.selectOptions(
      screen.getByRole('combobox', { name: 'Second metric' }),
      'goals_per60',
    );
    await user.click(screen.getByRole('radio', { name: /minus/i }));
    await user.click(screen.getByRole('button', { name: 'Use formula' }));
    await waitFor(() => expect(search(router).get('metric')).toBe('sub:points_per60:goals_per60'));
    expect(screen.getByRole('button', { name: 'Edit formula for metric' })).toBeInTheDocument();
  });

  it('says so when nobody qualifies', async () => {
    server.use(
      http.get('/api/v1/skaters', () =>
        HttpResponse.json({ ...skaterTable(['points_per60']), rows: [] }),
      ),
    );
    renderRoute('/make?chart=bar&entity=skaters&metric=points_per60');
    expect(
      await screen.findByRole('heading', { name: 'Nothing matches these settings' }),
    ).toBeInTheDocument();
  });

  it('sends old studio links to the builder', async () => {
    const { router } = renderRoute('/studio/leaderboard?metric=goals_per60&team=TOR&n=10');
    await waitFor(() => expect(router.state.location.pathname).toBe('/make'));
    expect(search(router).get('chart')).toBe('bar');
    expect(search(router).get('metric')).toBe('goals_per60');
    expect(search(router).get('teams')).toBe('TOR');
  });
});

describe('other pages and shell', () => {
  it('explains the methodology with a glossary built from the catalog', async () => {
    const { container } = renderRoute('/methodology');
    expect(
      await screen.findByRole('heading', { level: 1, name: 'Methodology' }),
    ).toBeInTheDocument();
    expect(await screen.findByRole('heading', { name: 'Skater metrics' })).toBeInTheDocument();
    const skaters = within(screen.getByRole('region', { name: 'Skater metrics' }));
    expect(skaters.getByText('Expected goal share')).toBeInTheDocument();
    expect(skaters.getByText(/Lower is better; percentiles are flipped/)).toBeInTheDocument();
    expect(
      screen.getByText(/blocks automated requests, so Iceplot does not scrape it/),
    ).toBeInTheDocument();
    await expectNoAxeViolations(container);
  });

  it('shows a helpful not-found page', async () => {
    const { container } = renderRoute('/no-such-page');
    expect(
      screen.getByRole('heading', { level: 1, name: 'That page doesn’t exist' }),
    ).toBeInTheDocument();
    expect(document.title).toBe('Page not found | Iceplot');
    await expectNoAxeViolations(container);
  });

  it('moves focus to the main region after navigating', async () => {
    const user = userEvent.setup();
    renderRoute('/');
    await user.click(
      within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', {
        name: 'Methodology',
      }),
    );
    await waitFor(() => expect(screen.getByRole('main')).toHaveFocus());
    expect(screen.getByRole('link', { name: 'Methodology' })).toHaveAttribute(
      'aria-current',
      'page',
    );
  });

  it('reports a server outage with a retry', async () => {
    server.use(
      http.get('/api/v1/catalog', () =>
        HttpResponse.json(
          { title: 'Unavailable', status: 503, detail: 'Data is loading.' },
          { status: 503 },
        ),
      ),
    );
    renderRoute('/studio/card');
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('The chart could not load');
    server.resetHandlers();
    await userEvent.click(within(alert).getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('img', { name: /Connor McDavid/ })).toBeInTheDocument();
  });

  it('tells the operator when no seasons are loaded', async () => {
    server.use(
      http.get('/api/v1/catalog', ({ request }) =>
        HttpResponse.json({
          updated_at: null,
          seasons: [],
          situations: [],
          metrics: { skater: [], team: [], card_default: [] },
          teams: [],
          _: request.url,
        }),
      ),
    );
    renderRoute('/studio/leaderboard');
    expect(await screen.findByRole('alert')).toHaveTextContent('No seasons have been loaded yet');
  });
});
