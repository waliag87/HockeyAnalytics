import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { safeNext } from '../../api/account';
import { savedCharts, seedAccount } from '../../test/accountsFake';
import { expectNoAxeViolations } from '../../test/axe';
import { renderRoute } from '../../test/renderRoute';
import { server } from '../../test/server';

const header = () => within(screen.getByRole('banner'));

describe('safeNext', () => {
  it('follows only paths on this site', () => {
    expect(safeNext('/studio/card?player=1')).toBe('/studio/card?player=1');
    for (const raw of [null, '', 'https://evil.example', '//evil.example', '/\\evil.example'])
      expect(safeNext(raw)).toBe('/my-charts');
  });
});

describe('sign in', () => {
  it('checks for empty fields, then explains wrong credentials and moves focus there', async () => {
    seedAccount('sam', { signedIn: false });
    const user = userEvent.setup();
    const { container } = renderRoute('/sign-in');
    expect(await screen.findByRole('heading', { level: 1, name: 'Sign in' })).toBeInTheDocument();
    expect(document.title).toBe('Sign in | Iceplot');
    expect(await header().findByRole('link', { name: 'Sign in' })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Sign in' }));
    const username = screen.getByLabelText('Username');
    expect(username).toHaveAttribute('aria-invalid', 'true');
    expect(username).toHaveAccessibleDescription('Enter a username.');
    expect(username).toHaveAttribute('autocomplete', 'username');
    expect(screen.getByLabelText('Password')).toHaveAttribute('autocomplete', 'current-password');

    await user.type(username, 'sam');
    await user.type(screen.getByLabelText('Password'), 'wrong password');
    await user.click(screen.getByRole('button', { name: 'Sign in' }));
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('The username or password is incorrect.');
    expect(alert).toHaveFocus();
    await expectNoAxeViolations(container);
  });

  it('reveals the password on request', async () => {
    const user = userEvent.setup();
    renderRoute('/sign-in');
    const password = await screen.findByLabelText('Password');
    expect(password).toHaveAttribute('type', 'password');
    const reveal = screen.getByRole('button', { name: 'Show password for password' });
    await user.click(reveal);
    expect(reveal).toHaveAttribute('aria-pressed', 'true');
    expect(password).toHaveAttribute('type', 'text');
  });

  it('returns to the page that asked, and shows who is signed in', async () => {
    seedAccount('sam', { signedIn: false });
    const user = userEvent.setup();
    const { router } = renderRoute(`/sign-in?next=${encodeURIComponent('/methodology?from=card')}`);
    await user.type(await screen.findByLabelText('Username'), 'SAM');
    await user.type(screen.getByLabelText('Password'), 'goals are good');
    await user.click(screen.getByRole('button', { name: 'Sign in' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/methodology'));
    expect(router.state.location.search).toBe('?from=card');
    expect(await header().findByRole('link', { name: 'sam, account settings' })).toHaveAttribute(
      'href',
      '/account',
    );
  });

  it('ignores a next parameter that leaves the site', async () => {
    seedAccount('sam', { signedIn: false });
    const user = userEvent.setup();
    const { router } = renderRoute('/sign-in?next=//evil.example/steal');
    expect(await screen.findByRole('link', { name: 'Create an account' })).toHaveAttribute(
      'href',
      '/create-account',
    );
    await user.type(screen.getByLabelText('Username'), 'sam');
    await user.type(screen.getByLabelText('Password'), 'goals are good');
    await user.click(screen.getByRole('button', { name: 'Sign in' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/my-charts'));
  });
});

describe('create account', () => {
  it('explains a taken username, then creates the account and opens My charts', async () => {
    seedAccount('sam', { signedIn: false });
    const user = userEvent.setup();
    const { router, container } = renderRoute('/create-account');
    const username = await screen.findByLabelText('Username');
    expect(username).toHaveAccessibleDescription(
      '3 to 32 letters, numbers, dots, dashes or underscores.',
    );
    expect(screen.getByLabelText('Password')).toHaveAttribute('autocomplete', 'new-password');
    await expectNoAxeViolations(container);

    await user.type(username, 'Sam');
    await user.type(screen.getByLabelText('Password'), 'a new password');
    await user.click(screen.getByRole('button', { name: 'Create account' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('That username is taken.');

    await user.clear(username);
    await user.type(username, 'jordan');
    await user.click(screen.getByRole('button', { name: 'Create account' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/my-charts'));
    expect(await screen.findByRole('heading', { name: 'No saved charts yet' })).toBeInTheDocument();
    expect(header().getByRole('link', { name: 'jordan, account settings' })).toBeInTheDocument();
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
  it('shows the account and signs out', async () => {
    seedAccount('sam');
    const user = userEvent.setup();
    const { router, container } = renderRoute('/account');
    expect(await screen.findByText('sam', { selector: 'dd' })).toBeInTheDocument();
    expect(screen.getByText('October 1, 2025')).toBeInTheDocument();
    await expectNoAxeViolations(container);
    await user.click(screen.getByRole('button', { name: 'Sign out' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/'));
    expect(await header().findByRole('link', { name: 'Sign in' })).toBeInTheDocument();
  });

  it('changes the password after checking the current one', async () => {
    seedAccount('sam');
    const user = userEvent.setup();
    renderRoute('/account');
    const panel = within(await screen.findByRole('region', { name: 'Change password' }));
    await user.click(panel.getByRole('button', { name: 'Change password' }));
    expect(panel.getByLabelText('Current password')).toHaveAccessibleDescription(
      'Enter your current password.',
    );

    await user.type(panel.getByLabelText('Current password'), 'not my password');
    await user.type(panel.getByLabelText('New password'), 'a better password');
    await user.click(panel.getByRole('button', { name: 'Change password' }));
    expect(await panel.findByRole('alert')).toHaveTextContent(
      'Your current password is incorrect.',
    );

    await user.clear(panel.getByLabelText('Current password'));
    await user.type(panel.getByLabelText('Current password'), 'goals are good');
    await user.click(panel.getByRole('button', { name: 'Change password' }));
    expect(await panel.findByRole('status')).toHaveTextContent('Password changed.');
    expect(panel.getByLabelText('New password')).toHaveValue('');
  });

  it('deletes the account only with the password', async () => {
    seedAccount('sam', { charts: [{ kind: 'card', title: 'McDavid', query: 'player=1' }] });
    const user = userEvent.setup();
    const { router } = renderRoute('/account');
    const panel = within(await screen.findByRole('region', { name: 'Delete account' }));
    await user.click(panel.getByRole('button', { name: 'Delete account and charts' }));
    expect(panel.getByLabelText('Your password')).toHaveAccessibleDescription(
      'Enter your password to confirm.',
    );
    await user.type(panel.getByLabelText('Your password'), 'goals are good');
    await user.click(panel.getByRole('button', { name: 'Delete account and charts' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/'));
    expect(savedCharts('sam')).toEqual([]);
    expect(await header().findByRole('link', { name: 'Sign in' })).toBeInTheDocument();
  });

  it('asks signed-out visitors to sign in', async () => {
    renderRoute('/account');
    expect(
      await screen.findByRole('heading', { name: 'You are not signed in' }),
    ).toBeInTheDocument();
  });
});
