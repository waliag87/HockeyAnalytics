import { placeLabels } from './labels';

const bounds = { x0: 0, y0: 0, x1: 400, y1: 300 };

it('places a lone label to the right of its point', () => {
  expect(placeLabels([{ id: 'a', text: 'TOR', x: 100, y: 100 }], bounds, 12)).toEqual([
    { id: 'a', text: 'TOR', x: 107, y: 104.2, anchor: 'start' },
  ]);
});

it('tries other sides before dropping a label', () => {
  const placed = placeLabels(
    [
      { id: 'a', text: 'AAA', x: 100, y: 100 },
      { id: 'b', text: 'BBB', x: 104, y: 100 },
    ],
    bounds,
    12,
  );
  expect(placed.map((l) => [l.id, l.anchor])).toEqual([
    ['a', 'start'],
    ['b', 'end'],
  ]);
});

it('keeps labels inside the plot and drops what cannot fit', () => {
  const edge = placeLabels([{ id: 'e', text: 'EDGE', x: 398, y: 150 }], bounds, 12);
  expect(edge[0]?.anchor).toBe('end');
  const crowd = Array.from({ length: 6 }, (_, i) => ({
    id: String(i),
    text: 'LONGLABEL',
    x: 200,
    y: 150,
  }));
  expect(placeLabels(crowd, bounds, 12).length).toBeLessThan(6);
});

it('sets a crowded label further out with a leader line when asked', () => {
  const crowd = [
    { id: 'a', text: 'AAA', x: 200, y: 150 },
    { id: 'b', text: 'BBB', x: 203, y: 150 },
    { id: 'c', text: 'CCC', x: 200, y: 153 },
    { id: 'd', text: 'DDD', x: 203, y: 153 },
  ];
  const without = placeLabels(crowd, bounds, 12);
  const withLeaders = placeLabels(crowd, bounds, 12, { leaders: true });
  expect(withLeaders.length).toBeGreaterThanOrEqual(without.length);
  expect(withLeaders.some((l) => l.leader)).toBe(true);
  expect(without.some((l) => l.leader)).toBe(false);
});
