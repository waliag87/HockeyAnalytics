import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Interactive, type Mark } from './Interactive';

const point = (id: string, cx: number, cy: number): Mark => ({
  id,
  cx,
  cy,
  name: `Name ${id}`,
  detail: id === 'b' ? '' : `Detail ${id}`,
  rows: [{ label: 'Goals', value: `${cx}` }],
});

const points = [point('a', 100, 100), point('b', 300, 200), point('c', 500, 300)];

const bars: Mark[] = [
  { ...point('x', 50, 50), box: { x0: 0, x1: 100, y0: 0, y1: 100 } },
  { ...point('y', 150, 50), box: { x0: 100, x1: 200, y0: 0, y1: 100 } },
];

function setup(props: Partial<Parameters<typeof Interactive>[0]> = {}) {
  const onToggle = props.onToggle;
  render(
    <Interactive
      title="Goals"
      marks={points}
      width={600}
      height={400}
      noun="points"
      {...props}
      onToggle={onToggle}
    >
      {(active) => (
        <svg viewBox="0 0 600 400" data-active={active?.id ?? ''}>
          <title>Chart</title>
        </svg>
      )}
    </Interactive>,
  );
  const app = screen.getByRole('application');
  const svg = app.querySelector('svg')!;
  // jsdom has no layout: draw the SVG at half its viewBox size, from (10, 20).
  svg.getBoundingClientRect = () =>
    ({ left: 10, top: 20, width: 300, height: 200, right: 310, bottom: 220 }) as DOMRect;
  const status = screen.getByRole('status');
  return { app, svg, status };
}

describe('interactive chart layer', () => {
  it('describes itself and how to use it', () => {
    const { app } = setup();
    expect(app).toHaveAccessibleName('Goals. Interactive points');
    expect(app).toHaveAccessibleDescription('Hover or use the arrow keys to read points.');
  });

  it('mentions highlighting only when marks can be highlighted', () => {
    const { app } = setup({ onToggle: () => {} });
    expect(app).toHaveAccessibleDescription(
      'Hover or use the arrow keys to read points. Click or press Enter to highlight one.',
    );
  });

  it('walks the marks with the arrow keys, wrapping at both ends', async () => {
    const user = userEvent.setup();
    const { app, svg, status } = setup();
    app.focus();
    await user.keyboard('{ArrowRight}');
    expect(svg).toHaveAttribute('data-active', 'a');
    expect(status).toHaveTextContent('Name a, Detail a. Goals 100.');
    await user.keyboard('{ArrowDown}');
    expect(svg).toHaveAttribute('data-active', 'b');
    // A mark without detail reads without the empty clause.
    expect(status).toHaveTextContent(/^Name b\. Goals 300\.$/);
    await user.keyboard('{End}');
    expect(svg).toHaveAttribute('data-active', 'c');
    await user.keyboard('{ArrowRight}');
    expect(svg).toHaveAttribute('data-active', 'a');
    await user.keyboard('{ArrowLeft}');
    expect(svg).toHaveAttribute('data-active', 'c');
    await user.keyboard('{ArrowUp}');
    expect(svg).toHaveAttribute('data-active', 'b');
    await user.keyboard('{Home}');
    expect(svg).toHaveAttribute('data-active', 'a');
    await user.keyboard('{Escape}');
    expect(svg).toHaveAttribute('data-active', '');
    expect(status).toBeEmptyDOMElement();
  });

  it('starts from the last mark when going backwards', async () => {
    const user = userEvent.setup();
    const { app, svg } = setup();
    app.focus();
    await user.keyboard('{ArrowLeft}');
    expect(svg).toHaveAttribute('data-active', 'c');
  });

  it('ignores other keys, and every key when there are no marks', async () => {
    const user = userEvent.setup();
    const { app, svg } = setup({ marks: [] });
    app.focus();
    await user.keyboard('{ArrowRight}');
    expect(svg).toHaveAttribute('data-active', '');
    fireEvent.pointerMove(app, { clientX: 60, clientY: 70 });
    expect(svg).toHaveAttribute('data-active', '');
  });

  it('highlights the active mark with Enter, Space or a click, and announces it', async () => {
    const user = userEvent.setup();
    const onToggle = vi.fn();
    const { app, status } = setup({ onToggle, highlighted: new Set(['a']) });
    app.focus();
    await user.keyboard('{Enter}');
    expect(onToggle).not.toHaveBeenCalled();
    await user.keyboard('{ArrowRight}');
    expect(status).toHaveTextContent('Name a, Detail a. Goals 100. Highlighted.');
    await user.keyboard('{Enter}');
    await user.keyboard(' ');
    expect(onToggle).toHaveBeenCalledTimes(2);
    expect(onToggle).toHaveBeenLastCalledWith('a');
    fireEvent.click(app);
    expect(onToggle).toHaveBeenCalledTimes(3);
  });

  it('clears the active mark when focus leaves', async () => {
    const user = userEvent.setup();
    const { app, svg } = setup();
    app.focus();
    await user.keyboard('{ArrowRight}');
    fireEvent.blur(app);
    expect(svg).toHaveAttribute('data-active', '');
  });

  it('hovers the nearest point within reach, scaled to SVG units', () => {
    const { app, svg } = setup();
    // Client (60, 70) is SVG (100, 100): exactly on point a.
    fireEvent.pointerMove(app, { clientX: 60, clientY: 70 });
    expect(svg).toHaveAttribute('data-active', 'a');
    const tooltip = app.querySelector('[aria-hidden="true"]') as HTMLElement;
    expect(tooltip).toHaveTextContent('Name aDetail aGoals100');
    // Left and top of the plot: the tooltip sits below and to the right.
    expect(tooltip.style.transform).toBe('translate(14px, 10px)');
    // Far from every point: nothing is active.
    fireEvent.pointerMove(app, { clientX: 210, clientY: 20 });
    expect(svg).toHaveAttribute('data-active', '');
    fireEvent.pointerMove(app, { clientX: 260, clientY: 170 });
    expect(svg).toHaveAttribute('data-active', 'c');
  });

  it('keeps the tooltip inside the plot near the right and bottom edges', () => {
    const { app } = setup();
    fireEvent.pointerMove(app, { clientX: 260, clientY: 170 });
    const tooltip = app.querySelector('[aria-hidden="true"]') as HTMLElement;
    expect(tooltip.style.transform).toBe('translate(calc(-100% - 14px), calc(-100% - 10px))');
    fireEvent.pointerLeave(app);
    expect(app.querySelector('[aria-hidden="true"]')).toBeNull();
  });

  it('hovers bars and cells anywhere inside their box', () => {
    const { app, svg } = setup({ marks: bars, noun: 'bars' });
    fireEvent.pointerMove(app, { clientX: 70, clientY: 25 });
    expect(svg).toHaveAttribute('data-active', 'y');
    fireEvent.pointerMove(app, { clientX: 15, clientY: 65 });
    expect(svg).toHaveAttribute('data-active', 'x');
    fireEvent.pointerMove(app, { clientX: 200, clientY: 150 });
    expect(svg).toHaveAttribute('data-active', '');
  });
});
