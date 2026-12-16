import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { googleSignInUrl, safeNext } from '../../api/account';
import { accountExists, savedCharts, seedAccount } from '../../test/accountsFake';
import { expectNoAxeViolations } from '../../test/axe';
import { renderRoute } from '../../test/renderRoute';
import { server } from '../../test/server';

const header = () => within(screen.getByRole('banner'));

describe('safeNext', () => {
  it('follows only paths on this site', () => {
    expect(safeNext('/studio/card?player=1')).toBe('/studio/card?player=1');
    for (const raw of [
      null,
      '',
      'https://evil.example',
      '//evil.example',
      '/\\evil.example',
      '/ok\\..\\x',
    ])
      expect(safeNext(raw)).toBe('/my-charts');
  });
});

describe('googleSignInUrl', () => {
  it('asks the server to return to a path on this site, and nowhere else', () => {
    expect(googleSignInUrl('/make?chart=bar&metric=goals')).toBe(
      '/api/v1/auth/google/start?return_to=%2Fmake%3Fchart%3Dbar%26metric%3Dgoals',
    );
    expect(googleSignInUrl('//evil.example')).toBe('/api/v1/auth/google/start?return_to=%2F');
  });
});

const googleButton = () => screen.findByRole('link', { name: 'Sign in with Google' });

describe('sign in', () => {
  it('offers one way in: Sign in with Google, returning to My charts by default', async () => {
    const { container } = renderRoute('/sign-in');
    expect(await screen.findByRole('heading', { level: 1, name: 'Sign in' })).toBeInTheDocument();
    expect(document.title).toBe('Sign in | Iceplot');
    expect(await header().findByRole('link', { name: 'Sign in' })).toBeInTheDocument();
    expect(await googleButton()).toHaveAttribute(
      'href',
      '/api/v1/auth/google/start?return_to=%2Fmy-charts',
    );
    expect(screen.queryByRole('textbox')).not.toBeInTheDocument();
    expect(screen.queryByText(/password/i, { selector: 'label' })).not.toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.getByText(/keeps your name, your email address/)).toBeInTheDocument();
    await expectNoAxeViolations(container);
  });

  it('carries the page that asked through Google and back', async () => {
    renderRoute(`/sign-in?next=${encodeURIComponent('/make?chart=scatter&entity=teams')}`);
    expect(await googleButton()).toHaveAttribute(
      'href',
      `/api/v1/auth/google/start?return_to=${encodeURIComponent('/make?chart=scatter&entity=teams')}`,
    );
  });

  it('ignores a next parameter that leaves the site', async () => {
    renderRoute('/sign-in?next=//evil.example/steal');
    expect(await googleButton()).toHaveAttribute(
      'href',
      '/api/v1/auth/google/start?return_to=%2Fmy-charts',
    );
  });

  it.each([
    ['cancelled', 'Signing in was cancelled'],
    ['failed', 'Signing in with Google didn’t work'],
    ['unavailable', 'Sign in with Google isn’t available right now'],
    ['limited', 'too many sign-in attempts'],
    ['something-new', 'Signing in with Google didn’t work'],
  ])('explains ?error=%s and moves focus to the explanation', async (code, text) => {
    const { container } = renderRoute(`/sign-in?error=${code}&next=%2Faccount`);
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(text);
    expect(alert).toHaveFocus();
    // Trying again still returns to where the person was going.
    expect(await googleButton()).toHaveAttribute(
      'href',
      '/api/v1/auth/google/start?return_to=%2Faccount',
    );
    await expectNoAxeViolations(container);
  });

  it.each(['/sign-up', '/create-account', '/register'])(
    'sends the old sign-up page %s to sign in',
    async (path) => {
      const { router } = renderRoute(`${path}?next=%2Fmake`);
      await waitFor(() => expect(router.state.location.pathname).toBe('/sign-in'));
      expect(router.state.location.search).toBe('?next=%2Fmake');
      expect(await googleButton()).toBeInTheDocument();
    },
  );

  it('shows who is signed in', async () => {
    seedAccount('Sam Reinhart');
    renderRoute('/sign-in');
    await googleButton();
    expect(
      await header().findByRole('link', { name: 'Sam Reinhart, account settings' }),
    ).toHaveAttribute('href', '/account');
  });
});

describe('my charts', () => {
  it('asks signed-out visitors to sign in', async () => {
    renderRoute('/my-charts');
    expect(
      await screen.findByRole('heading', { name: 'Sign in to see your saved charts' }),
    ).toBeInTheDocument();
    expect(within(screen.getByRole('main')).getByRole('link', { name: 'Sign in' })).toHaveAttribute(
      'href',
      '/sign-in?next=%2Fmy-charts',
    );
  });

  it('lists saved charts, newest first, each opening its studio', async () => {
    seedAccount('sam', {
      charts: [
        { kind: 'scatter', title: 'Shooters', query: 'x=ixg&y=goals' },
        { kind: 'card', title: 'McDavid', query: 'player=8478402' },
      ],
    });
    const { container } = renderRoute('/my-charts');
    const list = await screen.findByRole('list', { name: 'Saved charts' });
    const links = within(list).getAllByRole('link');
    expect(links.map((l) => [l.textContent, l.getAttribute('href')])).toEqual([
      ['Shooters', '/studio/scatter?x=ixg&y=goals'],
      ['McDavid', '/studio/card?player=8478402'],
    ]);
    expect(within(list).getByText(/Scatter plot, saved/)).toBeInTheDocument();
    expect(screen.getByText('2 saved charts')).toBeInTheDocument();
    expect(document.title).toBe('My charts | Iceplot');
    await expectNoAxeViolations(container);
  });

  it('renames a chart in place and returns focus to its button', async () => {
    seedAccount('sam', { charts: [{ kind: 'card', title: 'McDavid', query: 'player=1' }] });
    const user = userEvent.setup();
    renderRoute('/my-charts');
    await user.click(await screen.findByRole('button', { name: 'Rename McDavid' }));
    const field = screen.getByLabelText('New name for “McDavid”');
    expect(field).toHaveFocus();
    await user.clear(field);
    await user.type(field, 'Connor, 2026');
    await user.click(screen.getByRole('button', { name: 'Save name' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Renamed to “Connor, 2026”.');
    expect(await screen.findByRole('link', { name: 'Connor, 2026' })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Rename Connor, 2026' })).toHaveFocus(),
    );
    expect(savedCharts('sam')[0]?.title).toBe('Connor, 2026');
  });

  it('shows why a rename failed', async () => {
    seedAccount('sam', { charts: [{ kind: 'card', title: 'McDavid', query: 'player=1' }] });
    const user = userEvent.setup();
    renderRoute('/my-charts');
    await user.click(await screen.findByRole('button', { name: 'Rename McDavid' }));
    await user.clear(screen.getByLabelText('New name for “McDavid”'));
    await user.click(screen.getByRole('button', { name: 'Save name' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Give the chart a name');
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Rename McDavid' })).toHaveFocus(),
    );
  });

  it('asks before deleting, and can keep the chart', async () => {
    seedAccount('sam', {
      charts: [
        { kind: 'card', title: 'McDavid', query: 'player=1' },
        { kind: 'leaderboard', title: 'Goals', query: 'metric=goals' },
      ],
    });
    const user = userEvent.setup();
    renderRoute('/my-charts');
    await user.click(await screen.findByRole('button', { name: 'Delete McDavid' }));
    const confirm = screen.getByRole('button', { name: 'Yes, delete “McDavid”' });
    expect(confirm).toHaveFocus();
    await user.click(screen.getByRole('button', { name: 'Keep it' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Delete McDavid' })).toHaveFocus(),
    );

    await user.click(screen.getByRole('button', { name: 'Delete McDavid' }));
    await user.click(screen.getByRole('button', { name: 'Yes, delete “McDavid”' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Deleted “McDavid”.');
    expect(screen.queryByRole('link', { name: 'McDavid' })).not.toBeInTheDocument();
    expect(screen.getByRole('heading', { level: 1, name: 'My charts' })).toHaveFocus();
    expect(savedCharts('sam').map((c) => c.title)).toEqual(['Goals']);
  });

  it('notices a session that ended elsewhere', async () => {
    seedAccount('sam');
    server.use(
      http.get('/api/v1/charts', () =>
        HttpResponse.json({ title: 'Not signed in', detail: 'Sign in.' }, { status: 401 }),
      ),
    );
    renderRoute('/my-charts');
    expect(
      await screen.findByRole('heading', { name: 'Sign in to see your saved charts' }),
    ).toBeInTheDocument();
    expect(header().getByRole('link', { name: 'Sign in' })).toBeInTheDocument();
  });
});

describe('account page', () => {
  it('shows the name and email address from Google, and signs out', async () => {
    seedAccount('Sam Reinhart', { email: 'sam@example.com' });
    const user = userEvent.setup();
    const { router, container } = renderRoute('/account');
    expect(await screen.findByText('Sam Reinhart', { selector: 'dd' })).toBeInTheDocument();
    expect(screen.getByText('sam@example.com', { selector: 'dd' })).toBeInTheDocument();
    expect(screen.queryByText(/password/i)).not.toBeInTheDocument();
    await expectNoAxeViolations(container);
    await user.click(screen.getByRole('button', { name: 'Sign out' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/'));
    expect(await header().findByRole('link', { name: 'Sign in' })).toBeInTheDocument();
  });

  it('asks before deleting the account, and can keep it', async () => {
    seedAccount('sam', { charts: [{ kind: 'card', title: 'McDavid', query: 'player=1' }] });
    const user = userEvent.setup();
    const { container } = renderRoute('/account');
    const panel = within(await screen.findByRole('region', { name: 'Delete account' }));
    await user.click(panel.getByRole('button', { name: 'Delete account and charts' }));
    const confirm = panel.getByRole('button', { name: 'Yes, delete my account and charts' });
    expect(confirm).toHaveFocus();
    expect(panel.getByRole('group', { name: 'Delete your account?' })).toBeInTheDocument();
    await expectNoAxeViolations(container);
    await user.click(panel.getByRole('button', { name: 'Keep my account' }));
    await waitFor(() =>
      expect(panel.getByRole('button', { name: 'Delete account and charts' })).toHaveFocus(),
    );
    expect(accountExists('sam')).toBe(true);
  });

  it('deletes the account and its charts', async () => {
    seedAccount('sam', { charts: [{ kind: 'card', title: 'McDavid', query: 'player=1' }] });
    const user = userEvent.setup();
    const { router } = renderRoute('/account');
    const panel = within(await screen.findByRole('region', { name: 'Delete account' }));
    await user.click(panel.getByRole('button', { name: 'Delete account and charts' }));
    await user.click(panel.getByRole('button', { name: 'Yes, delete my account and charts' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/'));
    expect(savedCharts('sam')).toEqual([]);
    expect(accountExists('sam')).toBe(false);
    expect(await header().findByRole('link', { name: 'Sign in' })).toBeInTheDocument();
  });

  it('asks signed-out visitors to sign in', async () => {
    renderRoute('/account');
    expect(
      await screen.findByRole('heading', { name: 'You are not signed in' }),
    ).toBeInTheDocument();
    expect(within(screen.getByRole('main')).getByRole('link', { name: 'Sign in' })).toHaveAttribute(
      'href',
      '/sign-in?next=%2Faccount',
    );
  });
});
