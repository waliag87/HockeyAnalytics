import { http, HttpResponse } from 'msw';
import { server } from '../test/server';
import { ApiError, getJson, sendJson, toSearch } from './client';

describe('toSearch', () => {
  it('skips empty values and joins lists', () => {
    expect(toSearch({ a: 1, b: '', c: null, d: undefined, e: ['x', 'y'], f: [] })).toBe(
      '?a=1&e=x%2Cy',
    );
    expect(toSearch({})).toBe('');
  });
});

describe('getJson', () => {
  it('returns parsed JSON', async () => {
    server.use(http.get('/api/v1/ping', () => HttpResponse.json({ ok: true })));
    await expect(getJson('/v1/ping')).resolves.toEqual({ ok: true });
  });

  it('turns problem documents into ApiError', async () => {
    server.use(
      http.get('/api/v1/bad', () =>
        HttpResponse.json(
          { title: 'Invalid request', detail: 'unknown metric `x`', status: 400 },
          { status: 400 },
        ),
      ),
    );
    const error = await getJson('/v1/bad').catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({
      status: 400,
      title: 'Invalid request',
      detail: 'unknown metric `x`',
    });
  });

  it('copes with non-JSON error bodies', async () => {
    server.use(http.get('/api/v1/html', () => new HttpResponse('<h1>oops</h1>', { status: 502 })));
    await expect(getJson('/v1/html')).rejects.toMatchObject({
      status: 502,
      detail: 'The server answered 502.',
    });
  });

  it('reports network failures in plain language', async () => {
    server.use(http.get('/api/v1/down', () => HttpResponse.error()));
    await expect(getJson('/v1/down')).rejects.toMatchObject({ status: 0, title: 'Network error' });
  });
});

describe('sendJson', () => {
  it('sends a JSON body and returns the parsed reply', async () => {
    let received: { method: string; type: string | null; body: unknown } | null = null;
    server.use(
      http.post('/api/v1/echo', async ({ request }) => {
        received = {
          method: request.method,
          type: request.headers.get('content-type'),
          body: await request.json(),
        };
        return HttpResponse.json({ ok: true }, { status: 201 });
      }),
    );
    await expect(sendJson('POST', '/v1/echo', { a: 1 })).resolves.toEqual({ ok: true });
    expect(received).toEqual({ method: 'POST', type: 'application/json', body: { a: 1 } });
  });

  it('resolves to undefined for 204 and sends no body when there is none', async () => {
    let type: string | null = 'unset';
    server.use(
      http.delete('/api/v1/thing', ({ request }) => {
        type = request.headers.get('content-type');
        return new HttpResponse(null, { status: 204 });
      }),
    );
    await expect(sendJson('DELETE', '/v1/thing')).resolves.toBeUndefined();
    expect(type).toBeNull();
  });

  it('turns problem documents into ApiError', async () => {
    server.use(
      http.put('/api/v1/nope', () =>
        HttpResponse.json({ title: 'Conflict', detail: 'Taken.' }, { status: 409 }),
      ),
    );
    const error = await sendJson('PUT', '/v1/nope', {}).catch((e: unknown) => e);
    expect(error).toMatchObject({ status: 409, title: 'Conflict', detail: 'Taken.' });
  });
});
