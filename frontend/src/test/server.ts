import { http, HttpResponse } from 'msw';
import { setupServer } from 'msw/node';
import { accountHandlers } from './accountsFake';
import { cards, catalog, players, skaterTable, teamTable } from './fixtures';

const list = (url: URL, key: string) =>
  (url.searchParams.get(key) ?? '').split(',').filter(Boolean);

export const handlers = [
  ...accountHandlers,
  http.get('/api/v1/catalog', () => HttpResponse.json(catalog)),
  http.get('/api/v1/skaters', ({ request }) => {
    const url = new URL(request.url);
    return HttpResponse.json(skaterTable(list(url, 'metrics')));
  }),
  http.get('/api/v1/teams', ({ request }) =>
    HttpResponse.json(teamTable(list(new URL(request.url), 'metrics'))),
  ),
  http.get('/api/v1/skaters/cards', ({ request }) => {
    const url = new URL(request.url);
    const metrics = list(url, 'metrics');
    return HttpResponse.json(
      cards(list(url, 'ids').map(Number), metrics.length ? metrics : catalog.metrics.card_default),
    );
  }),
  http.get('/api/v1/skaters/search', ({ request }) => {
    const q = (new URL(request.url).searchParams.get('q') ?? '').toLowerCase();
    const fold = (s: string) =>
      s
        .normalize('NFD')
        .replace(/\p{Diacritic}/gu, '')
        .toLowerCase();
    return HttpResponse.json({
      season: 2026,
      results: players.filter((p) => fold(p.name).includes(fold(q))),
    });
  }),
];

export const server = setupServer(...handlers);
