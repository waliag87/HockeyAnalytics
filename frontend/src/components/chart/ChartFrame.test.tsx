import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ApiError } from '../../api/client';
import { expectNoAxeViolations } from '../../test/axe';
import { renderWithProviders } from '../../test/render';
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

function renderFrame() {
  return renderWithProviders(
    <ChartFrame filename="Connor McDavid card" table={table} busy={false}>
      {(width) => (
        <svg data-chart="" viewBox={`0 0 ${width} 300`} role="img" aria-label="Chart">
          <rect width={width} height={300} />
        </svg>
      )}
    </ChartFrame>,
  );
}

describe('ChartFrame', () => {
  it('renders the chart at the measured width and toggles an accessible data table', async () => {
    const { container } = renderFrame();
    expect(screen.getByRole('img', { name: 'Chart' })).toHaveAttribute('viewBox', '0 0 960 300');
    const toggle = screen.getByRole('button', { name: 'Show data table' });
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await userEvent.click(toggle);
    expect(screen.getByRole('button', { name: 'Hide data table' })).toHaveAttribute(
      'aria-expanded',
      'true',
    );
    const tableEl = screen.getByRole('table', { name: 'Goals by player' });
    expect(tableEl).toBeVisible();
    expect(screen.getByRole('rowheader', { name: 'Connor McDavid' })).toBeInTheDocument();
    await expectNoAxeViolations(container);
  });

  it('copies the share link and confirms it', async () => {
    const user = userEvent.setup();
    renderFrame();
    await user.click(screen.getByRole('button', { name: 'Copy link' }));
    expect(screen.getByRole('status')).toHaveTextContent('Link copied');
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
    await userEvent.click(screen.getByRole('button', { name: 'Download SVG' }));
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
