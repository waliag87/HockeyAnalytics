import { http, HttpResponse } from 'msw';
import { server } from '../../test/server';
import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ApiError } from '../../api/client';
import { expectNoAxeViolations } from '../../test/axe';
import { renderWithProviders } from '../../test/render';
import { savedCharts, seedAccount } from '../../test/accountsFake';
import { createMemoryRouter, RouterProvider } from 'react-router';
import { EmptyState, ErrorState, Loading } from '../status/Status';
import { ChartFrame } from './ChartFrame';
import { DataTable } from './DataTable';

const table = (
  <DataTable
    caption="Goals by player"
    columns={[
      { key: 'n', header: 'Player', rowHeader: true, cell: (r: { n: string; g: number }) => r.n },
      { key: 'g', header: 'G', title: 'Goals', numeric: true, cell: (r) => String(r.g) },
    ]}
    rows={[{ n: 'Connor McDavid', g: 30 }]}
    rowKey={(r) => r.n}
  />
);

function renderFrame(url = '/studio/card?player=8478402') {
  const frame = (
    <ChartFrame kind="card" title="Connor McDavid card" table={table} busy={false}>
      {(width) => (
        <svg data-chart="" viewBox={`0 0 ${width} 300`} role="img" aria-label="Chart">
          <rect width={width} height={300} />
        </svg>
      )}
    </ChartFrame>
  );
  const router = createMemoryRouter(
    [
      { path: '/studio/card', element: frame },
      { path: '*', element: <p>Elsewhere</p> },
    ],
    { initialEntries: [url] },
  );
  return { ...renderWithProviders(<RouterProvider router={router} />), router };
}

describe('ChartFrame saving', () => {
  it('offers to sign in and come back when signed out', async () => {
    const { router } = renderFrame();
    const link = await screen.findByRole('link', { name: 'Sign in to save' });
    await userEvent.click(link);
    expect(router.state.location.pathname).toBe('/sign-in');
    expect(new URLSearchParams(router.state.location.search).get('next')).toBe(
      '/studio/card?player=8478402',
    );
  });

  it('saves the chart with its studio and settings, then links to My charts', async () => {
    seedAccount('sam');
    const user = userEvent.setup();
    renderFrame();
    await user.click(await screen.findByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('status')).toHaveTextContent(
      'Saved “Connor McDavid card” to My charts.',
    );
    expect(screen.getByRole('link', { name: 'View My charts' })).toHaveAttribute(
      'href',
      '/my-charts',
    );
    expect(savedCharts('sam')).toMatchObject([
      { kind: 'card', title: 'Connor McDavid card', query: 'player=8478402' },
    ]);
    expect(screen.getByRole('button', { name: 'Saved' })).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Dismiss' }));
    expect(screen.queryByRole('link', { name: 'View My charts' })).not.toBeInTheDocument();
  });

  it('explains a failed save', async () => {
    seedAccount('sam');
    server.use(
      http.post('/api/v1/charts', () =>
        HttpResponse.json(
          { title: 'Conflict', detail: 'You have 500 saved charts.', status: 409 },
          { status: 409 },
        ),
      ),
    );
    const user = userEvent.setup();
    renderFrame();
    await user.click(await screen.findByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('status')).toHaveTextContent(
      'Could not save the chart. You have 500 saved charts.',
    );
    expect(screen.queryByRole('link', { name: 'View My charts' })).not.toBeInTheDocument();
  });
});

describe('ChartFrame', () => {
  it('renders the chart at the measured width and switches to an accessible data tab', async () => {
    const user = userEvent.setup();
    const { container } = renderFrame();
    expect(screen.getByRole('img', { name: 'Chart' })).toHaveAttribute('viewBox', '0 0 960 300');
    const chartTab = screen.getByRole('tab', { name: 'Chart' });
    const dataTab = screen.getByRole('tab', { name: 'Data' });
    expect(chartTab).toHaveAttribute('aria-selected', 'true');
    expect(screen.queryByRole('table', { name: 'Goals by player' })).not.toBeInTheDocument();
    await user.click(dataTab);
    expect(dataTab).toHaveAttribute('aria-selected', 'true');
    const tableEl = screen.getByRole('table', { name: 'Goals by player' });
    expect(tableEl).toBeVisible();
    expect(screen.getByRole('rowheader', { name: 'Connor McDavid' })).toBeInTheDocument();
    await expectNoAxeViolations(container);
    await user.keyboard('{ArrowLeft}');
    expect(chartTab).toHaveFocus();
    expect(chartTab).toHaveAttribute('aria-selected', 'true');
    await user.keyboard('{End}');
    expect(dataTab).toHaveFocus();
  });

  it('opens and closes the download choices from the keyboard', async () => {
    const user = userEvent.setup();
    renderFrame();
    const button = screen.getByRole('button', { name: 'Download' });
    expect(button).toHaveAttribute('aria-expanded', 'false');
    await user.click(button);
    expect(button).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByRole('button', { name: /PNG image/ })).toBeVisible();
    await user.keyboard('{Escape}');
    expect(button).toHaveAttribute('aria-expanded', 'false');
    expect(button).toHaveFocus();
  });

  it('downloads the table as CSV', async () => {
    const created: Blob[] = [];
    Object.assign(URL, {
      createObjectURL: vi.fn((blob: Blob) => {
        created.push(blob);
        return 'blob:x';
      }),
      revokeObjectURL: vi.fn(),
    });
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => undefined);
    const user = userEvent.setup();
    renderFrame();
    await user.click(screen.getByRole('button', { name: 'Download' }));
    await user.click(screen.getByRole('button', { name: /CSV data/ }));
    expect(screen.getByRole('status')).toHaveTextContent('Downloaded connor-mcdavid-card.csv.');
    await expect(created[0]!.text()).resolves.toBe('"Player","G"\r\n"Connor McDavid","30"');
    vi.restoreAllMocks();
  });

  it('copies the share link and confirms it', async () => {
    const user = userEvent.setup();
    renderFrame();
    await user.click(screen.getByRole('button', { name: 'Copy link' }));
    expect(screen.getByRole('status')).toHaveTextContent('Link copied');
    expect(screen.getByRole('button', { name: 'Copied' })).toBeInTheDocument();
    await expect(navigator.clipboard.readText()).resolves.toBe(window.location.href);
  });

  it('explains when copying is blocked', async () => {
    const user = userEvent.setup();
    renderFrame();
    vi.spyOn(navigator.clipboard, 'writeText').mockRejectedValueOnce(new Error('denied'));
    await user.click(screen.getByRole('button', { name: 'Copy link' }));
    expect(screen.getByRole('status')).toHaveTextContent('Copy the address bar instead');
  });

  it('downloads an SVG export', async () => {
    const created: Blob[] = [];
    const createObjectURL = vi.fn((blob: Blob) => {
      created.push(blob);
      return 'blob:x';
    });
    Object.assign(URL, { createObjectURL, revokeObjectURL: vi.fn() });
    const click = vi
      .spyOn(HTMLAnchorElement.prototype, 'click')
      .mockImplementation(() => undefined);
    renderFrame();
    await userEvent.click(screen.getByRole('button', { name: 'Download' }));
    await userEvent.click(screen.getByRole('button', { name: /SVG vector/ }));
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent('Downloaded connor-mcdavid-card.svg.'),
    );
    expect(click).toHaveBeenCalled();
    expect(created[0]?.type).toBe('image/svg+xml');
    await expect(created[0]!.text()).resolves.toContain('xmlns="http://www.w3.org/2000/svg"');
    vi.restoreAllMocks();
  });
});

describe('status states', () => {
  it('announces loading and errors', async () => {
    const onRetry = vi.fn();
    const { container } = renderWithProviders(
      <>
        <Loading />
        <ErrorState
          error={new ApiError(404, 'Not found', 'No data for 2010–11.')}
          onRetry={onRetry}
        />
        <EmptyState title="Pick a player">
          <p>Search above.</p>
        </EmptyState>
      </>,
    );
    expect(screen.getByRole('status')).toHaveTextContent('Loading chart data');
    expect(screen.getByRole('alert')).toHaveTextContent(
      'Nothing to show for this selectionNo data for 2010–11.',
    );
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(onRetry).toHaveBeenCalled();
    await expectNoAxeViolations(container);
  });

  it('describes generic errors', () => {
    renderWithProviders(<ErrorState error={new Error('Boom')} />);
    expect(screen.getByRole('alert')).toHaveTextContent('The chart could not loadBoom');
  });
});
