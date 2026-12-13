/** Greedy, collision-aware placement of point labels. */
import { textWidth } from './text';

export interface LabelCandidate {
  id: string;
  text: string;
  x: number;
  y: number;
}

export interface PlacedLabel {
  id: string;
  text: string;
  x: number;
  y: number;
  anchor: 'start' | 'middle' | 'end';
}

export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

const overlaps = (a: Box, b: Box) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;

/**
 * Places labels in priority order, trying right, left, above, below and then the
 * four diagonals of each point. A label may not overlap another label, an obstacle
 * (every point marker, fixed captions) or leave the bounds; labels that cannot be
 * placed are dropped (their values remain in the tooltip and data table).
 */
export function placeLabels(
  candidates: readonly LabelCandidate[],
  bounds: Box,
  fontSize: number,
  { gap = 7, obstacles = [] }: { gap?: number; obstacles?: readonly Box[] } = {},
): PlacedLabel[] {
  const placed: PlacedLabel[] = [];
  const boxes: Box[] = [...obstacles];
  for (const c of candidates) {
    const w = textWidth(c.text, fontSize);
    const h = fontSize;
    const d = gap * 0.75;
    const at = (x: number, baseline: number, anchor: PlacedLabel['anchor']): [PlacedLabel, Box] => {
      const x0 = anchor === 'start' ? x : anchor === 'end' ? x - w : x - w / 2;
      return [
        { ...c, x, y: baseline, anchor },
        { x0, y0: baseline - h * 0.85, x1: x0 + w, y1: baseline + h * 0.15 },
      ];
    };
    const options = [
      at(c.x + gap, c.y + h * 0.35, 'start'),
      at(c.x - gap, c.y + h * 0.35, 'end'),
      at(c.x, c.y - gap - 1, 'middle'),
      at(c.x, c.y + gap + h * 0.85, 'middle'),
      at(c.x + d, c.y - d, 'start'),
      at(c.x + d, c.y + d + h * 0.7, 'start'),
      at(c.x - d, c.y - d, 'end'),
      at(c.x - d, c.y + d + h * 0.7, 'end'),
    ];
    const fit = options.find(
      ([, box]) =>
        box.x0 >= bounds.x0 &&
        box.x1 <= bounds.x1 &&
        box.y0 >= bounds.y0 &&
        box.y1 <= bounds.y1 &&
        !boxes.some((b) => overlaps(b, box)),
    );
    if (fit) {
      placed.push(fit[0]);
      boxes.push(fit[1]);
    }
  }
  return placed;
}
