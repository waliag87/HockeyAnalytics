import { render, screen } from '@testing-library/react';
import { createMemoryRouter, RouterProvider } from 'react-router';
import { ApiError } from '../api/client';
import { RouteError } from '../pages/RouteError';
import { createQueryClient } from './queryClient';

describe('query client', () => {
  const retry = createQueryClient().getDefaultOptions().queries?.retry as (
    failures: number,
    error: unknown,
  ) => boolean;

  it('does not retry requests the server rejected', () => {
    expect(retry(0, new ApiError(404, 'Not found', 'No such player.'))).toBe(false);
    expect(retry(0, new ApiError(400, 'Bad request', 'Unknown metric.'))).toBe(false);
  });

  it('retries outages and network failures twice', () => {
    expect(retry(0, new ApiError(503, 'Unavailable', 'Loading.'))).toBe(true);
    expect(retry(1, new TypeError('Failed to fetch'))).toBe(true);
    expect(retry(2, new TypeError('Failed to fetch'))).toBe(false);
  });
});

describe('route errors', () => {
  it('replaces a crashed page with a recoverable message', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    function Broken(): never {
      throw new Error('Chart exploded');
    }
    const router = createMemoryRouter([
      { path: '/', element: <Broken />, errorElement: <RouteError /> },
    ]);
    render(<RouterProvider router={router} />);
    expect(
      await screen.findByRole('heading', { name: 'Something broke on this page' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Chart exploded')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Go to the home page' })).toHaveAttribute('href', '/');
    vi.restoreAllMocks();
  });

  it('describes HTTP-style route errors', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    const router = createMemoryRouter([
      {
        path: '/',
        loader: () => {
          // React Router's documented way to raise an HTTP error from a loader.
          // eslint-disable-next-line @typescript-eslint/only-throw-error
          throw new Response('Gone', { status: 410, statusText: 'Gone' });
        },
        element: null,
        errorElement: <RouteError />,
      },
    ]);
    render(<RouterProvider router={router} />);
    expect(await screen.findByText('410 Gone')).toBeInTheDocument();
    vi.restoreAllMocks();
  });
});
