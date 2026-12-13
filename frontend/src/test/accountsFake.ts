/**
 * An in-memory stand-in for the account API, faithful to its status codes and
 * messages. One browser, one session: `signedInAs` plays the role of the cookie.
 */
import { http, HttpResponse } from 'msw';
import type { ChartKind, NewChart, SavedChart } from '../api/account';

interface Account {
  username: string;
  password: string;
  createdAt: string;
}

const state = {
  accounts: new Map<string, Account>(),
  charts: new Map<string, SavedChart[]>(),
  signedInAs: null as string | null,
  nextId: 1,
};

const NOW = '2026-11-02T15:04:05Z';

export function resetAccounts() {
  state.accounts.clear();
  state.charts.clear();
  state.signedInAs = null;
  state.nextId = 1;
}

/** Creates an account, optionally with saved charts, and optionally signs it in. */
export function seedAccount(
  username: string,
  { password = 'goals are good', signedIn = true, charts = [] as NewChart[] } = {},
) {
  const key = username.toLowerCase();
  state.accounts.set(key, { username, password, createdAt: '2025-10-01T12:00:00Z' });
  state.charts.set(
    key,
    charts.map((c, i) => ({
      ...c,
      id: state.nextId++,
      createdAt: NOW,
      updatedAt: `2026-11-0${String(9 - i)}T12:00:00Z`,
    })),
  );
  if (signedIn) state.signedInAs = key;
}

export const savedCharts = (username: string) => state.charts.get(username.toLowerCase()) ?? [];

const problem = (status: number, title: string, detail: string) =>
  HttpResponse.json({ type: 'about:blank', title, status, detail }, { status });
const signedOut = () => problem(401, 'Not signed in', 'Sign in to use your saved charts.');
const me = () => (state.signedInAs ? state.accounts.get(state.signedInAs) : undefined);
const user = (a: Account) => ({ username: a.username, createdAt: a.createdAt });

type Body = Record<string, string | undefined>;

export const accountHandlers = [
  http.get('/api/v1/auth/me', () => {
    const account = me();
    return account ? HttpResponse.json(user(account)) : signedOut();
  }),
  http.post('/api/v1/auth/register', async ({ request }) => {
    const { username = '', password = '' } = (await request.json()) as Body;
    if (!/^[A-Za-z0-9][A-Za-z0-9._-]{2,31}$/.test(username.trim()))
      return problem(
        400,
        'Invalid request',
        'Choose a username of 3 to 32 characters, using letters, numbers, dots, dashes or underscores, and starting with a letter or number.',
      );
    if (Array.from(password).length < 8)
      return problem(400, 'Invalid request', 'Use a password of at least 8 characters.');
    const key = username.trim().toLowerCase();
    if (state.accounts.has(key))
      return problem(409, 'Conflict', 'That username is taken. Try another.');
    seedAccount(username.trim(), { password });
    const account = me();
    return account ? HttpResponse.json(user(account), { status: 201 }) : signedOut();
  }),
  http.post('/api/v1/auth/login', async ({ request }) => {
    const { username = '', password = '' } = (await request.json()) as Body;
    const key = username.trim().toLowerCase();
    const account = state.accounts.get(key);
    if (account?.password !== password)
      return problem(401, 'Not signed in', 'The username or password is incorrect.');
    state.signedInAs = key;
    return HttpResponse.json(user(account));
  }),
  http.post('/api/v1/auth/logout', () => {
    state.signedInAs = null;
    return new HttpResponse(null, { status: 204 });
  }),
  http.put('/api/v1/auth/password', async ({ request }) => {
    const account = me();
    if (!account) return signedOut();
    const { currentPassword, newPassword = '' } = (await request.json()) as Body;
    if (currentPassword !== account.password)
      return problem(400, 'Invalid request', 'Your current password is incorrect.');
    if (Array.from(newPassword).length < 8)
      return problem(400, 'Invalid request', 'Use a password of at least 8 characters.');
    account.password = newPassword;
    return new HttpResponse(null, { status: 204 });
  }),
  http.delete('/api/v1/auth/me', async ({ request }) => {
    const account = me();
    if (!account || !state.signedInAs) return signedOut();
    const { password } = (await request.json()) as Body;
    if (password !== account.password)
      return problem(400, 'Invalid request', 'Your current password is incorrect.');
    state.accounts.delete(state.signedInAs);
    state.charts.delete(state.signedInAs);
    state.signedInAs = null;
    return new HttpResponse(null, { status: 204 });
  }),
  http.get('/api/v1/charts', () =>
    state.signedInAs
      ? HttpResponse.json({
          charts: [...savedCharts(state.signedInAs)].sort((a, b) =>
            b.updatedAt.localeCompare(a.updatedAt),
          ),
        })
      : signedOut(),
  ),
  http.post('/api/v1/charts', async ({ request }) => {
    if (!state.signedInAs) return signedOut();
    const body = (await request.json()) as { kind: ChartKind; title: string; query: string };
    const title = body.title.trim();
    if (!title)
      return problem(400, 'Invalid request', 'Give the chart a name of 1 to 120 characters.');
    const charts = savedCharts(state.signedInAs);
    const existing = charts.find((c) => c.kind === body.kind && c.query === body.query);
    const updatedAt = `2026-12-${String(10 + state.nextId).padStart(2, '0')}T12:00:00Z`;
    if (existing) {
      Object.assign(existing, { title, updatedAt });
      return HttpResponse.json(existing);
    }
    const chart: SavedChart = { ...body, title, id: state.nextId++, createdAt: NOW, updatedAt };
    state.charts.set(state.signedInAs, [...charts, chart]);
    return HttpResponse.json(chart, { status: 201 });
  }),
  http.patch('/api/v1/charts/:id', async ({ request, params }) => {
    if (!state.signedInAs) return signedOut();
    const chart = savedCharts(state.signedInAs).find((c) => c.id === Number(params.id));
    if (!chart) return problem(404, 'Not found', 'That chart was not found in your saved charts.');
    const { title = '' } = (await request.json()) as Body;
    if (!title.trim())
      return problem(400, 'Invalid request', 'Give the chart a name of 1 to 120 characters.');
    chart.title = title.trim();
    return HttpResponse.json(chart);
  }),
  http.delete('/api/v1/charts/:id', ({ params }) => {
    if (!state.signedInAs) return signedOut();
    const charts = savedCharts(state.signedInAs);
    if (!charts.some((c) => c.id === Number(params.id)))
      return problem(404, 'Not found', 'That chart was not found in your saved charts.');
    state.charts.set(
      state.signedInAs,
      charts.filter((c) => c.id !== Number(params.id)),
    );
    return new HttpResponse(null, { status: 204 });
  }),
];
