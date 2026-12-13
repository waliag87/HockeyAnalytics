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
  it('leads with the promise and a live chart, and links to every studio', async () => {
    const { container } = renderRoute('/');
    expect(
      screen.getByRole('heading', {
        level: 1,
        name: 'Chart any NHL player or team in under a minute.',
      }),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole('img', {
        name: /Expected goals against per 60 and expected goals for per 60/,
      }),
    ).toBeInTheDocument();
    const tiles = within(screen.getByRole('region', { name: 'Pick a chart' }));
    for (const name of [/Player card/, /Compare/, /Scatter/, /Leaderboard/])
      expect(tiles.getByRole('link', { name })).toBeInTheDocument();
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
    await user.click(screen.getByRole('button', { name: 'Show data table' }));
    const table = within(screen.getByRole('table', { name: 'Connor McDavid, 2026–27, 5-on-5' }));
    expect(table.getByRole('columnheader', { name: 'Median forward' })).toBeInTheDocument();
    expect(table.getByRole('rowheader', { name: 'Time on ice per game' })).toBeInTheDocument();
  });

  it('switches player through the search box', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/studio/card?season=2026&player=8478402');
    await screen.findByRole('img', { name: /Connor McDavid/ });
    await user.type(screen.getByRole('combobox', { name: 'Player' }), 'stut');
    await user.click(await screen.findByRole('option', { name: /Tim Stützle/ }));
    await waitFor(() => expect(search(router).get('player')).toBe('8482116'));
    expect(
      await screen.findByRole('img', { name: 'Tim Stützle, 2026–27 percentile card' }),
    ).toBeInTheDocument();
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
    await user.click(screen.getByRole('button', { name: 'Show data table' }));
    const table = screen.getByRole('table', { name: /Connor McDavid vs Mitch Marner/ });
    expect(
      within(table).getByRole('columnheader', { name: 'Mitch Marner percentile' }),
    ).toBeInTheDocument();
    expect(
      within(table).getByRole('rowheader', { name: 'Expected goal share' }),
    ).toBeInTheDocument();
  });
});

describe('scatter studio', () => {
  it('plots teams by default and highlights a chosen team', async () => {
    const user = userEvent.setup();
    const { router, container } = renderRoute('/studio/scatter');
    expect(
      await screen.findByRole('img', {
        name: /Expected goals against per 60 and expected goals for per 60/,
      }),
    ).toBeInTheDocument();
    expect(search(router).get('entity')).toBe('teams');
    expect(screen.queryByRole('spinbutton', { name: 'Minimum ice time' })).not.toBeInTheDocument();
    const add = screen.getByRole('button', { name: 'Highlight' });
    expect(add).toBeDisabled();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Highlight a team' }), 'TOR');
    await user.click(add);
    await waitFor(() => expect(search(router).get('hl')).toBe('TOR'));
    expect(screen.getByRole('button', { name: 'Remove Toronto Maple Leafs' })).toBeInTheDocument();
    await expectNoAxeViolations(container);
  });

  it('highlights skaters from search and lists every point in the table', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/studio/scatter?entity=skaters&season=2026&pos=F');
    expect(
      await screen.findByRole('img', { name: /Expected goals against per 60/ }),
    ).toHaveAccessibleDescription(/Scatter plot of 4 points/);
    await user.type(screen.getByRole('combobox', { name: 'Highlight a player' }), 'cauf');
    await user.click(await screen.findByRole('option', { name: /Cole Caufield/ }));
    await waitFor(() => expect(search(router).get('hl')).toBe('8481540'));
    await user.click(screen.getByRole('button', { name: 'Remove Cole Caufield' }));
    await waitFor(() => expect(search(router).has('hl')).toBe(false));
    await user.click(screen.getByRole('button', { name: 'Show data table' }));
    const table = within(screen.getByRole('table'));
    expect(table.getAllByRole('rowheader').map((c) => c.textContent)).toEqual([
      'Connor McDavid',
      'Tim Stützle',
      'Mitch Marner',
      'Cole Caufield',
    ]);
    expect(table.getByRole('columnheader', { name: 'Team and position' })).toBeInTheDocument();
  });

  it('switches to skaters and resets highlights and metrics', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/studio/scatter?entity=teams&season=2026&hl=TOR&x=gsax');
    await screen.findByRole('img', { name: /goals saved above expected/ });
    await user.click(screen.getByRole('radio', { name: 'Skaters' }));
    await waitFor(() => expect(search(router).get('entity')).toBe('skaters'));
    expect(search(router).has('hl')).toBe(false);
    expect(search(router).get('x')).toBe('xgf_per60');
    expect(await screen.findByRole('spinbutton', { name: 'Minimum ice time' })).toBeInTheDocument();
    expect(screen.getByRole('combobox', { name: 'Positions' })).toBeInTheDocument();
  });
});

describe('leaderboard studio', () => {
  it('ranks skaters and follows order, team and size changes', async () => {
    const user = userEvent.setup();
    const { router, container } = renderRoute('/studio/leaderboard');
    expect(await screen.findByRole('img', { name: 'Highest points per 60' })).toBeInTheDocument();
    expect(document.title).toBe('Highest points per 60 | Iceplot');
    await user.click(screen.getByRole('radio', { name: 'Lowest first' }));
    await waitFor(() => expect(search(router).get('order')).toBe('asc'));
    expect(await screen.findByRole('img', { name: 'Lowest points per 60' })).toBeInTheDocument();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Team' }), 'EDM');
    await waitFor(() => expect(search(router).get('team')).toBe('EDM'));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Show' }), '10');
    await waitFor(() => expect(search(router).get('n')).toBe('10'));
    await user.click(screen.getByRole('button', { name: 'Show data table' }));
    const table = within(screen.getByRole('table'));
    expect(table.getAllByRole('row')[1]).toHaveTextContent(/^1Cole Caufield/);
    await expectNoAxeViolations(container);
  });

  it('says so when nobody qualifies', async () => {
    server.use(
      http.get('/api/v1/skaters', () =>
        HttpResponse.json({ ...skaterTable(['points_per60']), rows: [] }),
      ),
    );
    renderRoute('/studio/leaderboard?season=2026');
    expect(
      await screen.findByRole('heading', { name: 'Nobody matches these settings' }),
    ).toBeInTheDocument();
  });

  it('ranks teams league-wide without skater filters', async () => {
    const user = userEvent.setup();
    const { router } = renderRoute('/studio/leaderboard?season=2026');
    await screen.findByRole('img', { name: /points per 60/ });
    await user.click(screen.getByRole('radio', { name: 'Teams' }));
    await waitFor(() => expect(search(router).get('entity')).toBe('teams'));
    expect(
      await screen.findByRole('img', { name: 'Highest expected goal share' }),
    ).toBeInTheDocument();
    expect(screen.queryByRole('combobox', { name: 'Team' })).not.toBeInTheDocument();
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
