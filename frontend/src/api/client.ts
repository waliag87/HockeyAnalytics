/** A small, typed fetch wrapper that turns problem+json responses into ApiError. */

export class ApiError extends Error {
  override readonly name = 'ApiError';
  constructor(
    readonly status: number,
    readonly title: string,
    readonly detail: string,
  ) {
    super(detail);
  }
}

export type QueryParams = Record<
  string,
  string | number | readonly (string | number)[] | null | undefined
>;

/** Builds a query string, skipping empty values and joining lists with commas. */
export function toSearch(params: QueryParams): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === null || value === undefined) continue;
    const text = Array.isArray(value) ? value.join(',') : String(value);
    if (text !== '') search.set(key, text);
  }
  const s = search.toString();
  return s ? `?${s}` : '';
}

interface Problem {
  title?: string;
  detail?: string;
}

const NETWORK_ERROR = new ApiError(
  0,
  'Network error',
  'Could not reach the Iceplot server. Check your connection and try again.',
);

async function request(url: string, init: RequestInit): Promise<Response> {
  let response: Response;
  try {
    response = await fetch(url, init);
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') throw error;
    throw NETWORK_ERROR;
  }
  if (!response.ok) {
    let problem: Problem = {};
    try {
      problem = (await response.json()) as Problem;
    } catch {
      /* Not a problem document; fall back to the status text. */
    }
    throw new ApiError(
      response.status,
      problem.title ?? response.statusText,
      problem.detail ?? `The server answered ${response.status}.`,
    );
  }
  return response;
}

export async function getJson<T>(
  path: string,
  params: QueryParams = {},
  signal?: AbortSignal,
): Promise<T> {
  const response = await request(`/api${path}${toSearch(params)}`, {
    headers: { Accept: 'application/json' },
    ...(signal ? { signal } : {}),
  });
  return (await response.json()) as T;
}

/**
 * Sends a JSON body with a state-changing method. Resolves to the parsed reply, or to
 * `undefined` for `204 No Content`. Cookies go along because the API is same-origin.
 */
export async function sendJson<T = undefined>(
  method: 'POST' | 'PUT' | 'PATCH' | 'DELETE',
  path: string,
  body?: unknown,
): Promise<T> {
  const response = await request(`/api${path}`, {
    method,
    headers: {
      Accept: 'application/json',
      ...(body === undefined ? {} : { 'Content-Type': 'application/json' }),
    },
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
  if (response.status === 204) return undefined as T;
  return (await response.json()) as T;
}
