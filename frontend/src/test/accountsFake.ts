/**
 * An in-memory stand-in for the account API, faithful to its status codes and
 * messages. One browser, one session: `signedInAs` plays the role of the cookie.
 * Signing in happens at Google, outside the page, so tests seed accounts instead.
 */
import { http, HttpResponse } from 'msw';
import type { ChartKind, NewChart, SavedChart, User } from '../api/account';

const state = {
  accounts: new Map<string, User>(),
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

/**
 * Creates an account as if its owner had signed in with Google, optionally with saved
 * charts, and optionally leaves it signed in. Accounts are keyed by their name here.
 */
export function seedAccount(
  name: string,
  {
    email = `${name.toLowerCase().replace(/\s+/g, '.')}@example.com`,
    signedIn = true,
    charts = [] as NewChart[],
  } = {},
) {
  state.accounts.set(name, { id: state.accounts.size + 1, name, email });
  state.charts.set(
    name,
    charts.map((c, i) => ({
      ...c,
      id: state.nextId++,
      createdAt: NOW,
      updatedAt: `2026-11-0${String(9 - i)}T12:00:00Z`,
    })),
  );
  if (signedIn) state.signedInAs = name;
}

export const savedCharts = (name: string) => state.charts.get(name) ?? [];
export const accountExists = (name: string) => state.accounts.has(name);

const problem = (status: number, title: string, detail: string) =>
  HttpResponse.json({ type: 'about:blank', title, status, detail }, { status });
const signedOut = () => problem(401, 'Not signed in', 'Sign in to use your saved charts.');
const me = () => (state.signedInAs ? state.accounts.get(state.signedInAs) : undefined);

type Body = Record<string, string | undefined>;

export const accountHandlers = [
  http.get('/api/v1/auth/me', () => {
    const account = me();
    return account ? HttpResponse.json(account) : signedOut();
  }),
  http.post('/api/v1/auth/logout', () => {
    state.signedInAs = null;
    return new HttpResponse(null, { status: 204 });
  }),
  http.delete('/api/v1/auth/me', () => {
    if (!me() || !state.signedInAs) return signedOut();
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
