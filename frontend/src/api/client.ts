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

export async function getJson<T>(
  path: string,
  params: QueryParams = {},
  signal?: AbortSignal,
): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`/api${path}${toSearch(params)}`, {
      headers: { Accept: 'application/json' },
      ...(signal ? { signal } : {}),
    });
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') throw error;
    throw new ApiError(
      0,
      'Network error',
      'Could not reach the Iceplot server. Check your connection and try again.',
    );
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
  return (await response.json()) as T;
}
