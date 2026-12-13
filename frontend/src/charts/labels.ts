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
  /** A thin line from the point to a label set further out, when one was needed. */
  leader?: { x1: number; y1: number; x2: number; y2: number };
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
 * (every point marker, rule labels, fixed captions) or leave the bounds. With
 * `leaders`, a label that fits nowhere next to its point is set further out with a
 * leader line; labels that still cannot be placed are dropped (their values remain
 * in the tooltip and data table).
 */
export function placeLabels(
  candidates: readonly LabelCandidate[],
  bounds: Box,
  fontSize: number,
  {
    gap = 7,
    obstacles = [],
    leaders = false,
  }: { gap?: number; obstacles?: readonly Box[]; leaders?: boolean } = {},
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
    const free = ([, box]: [PlacedLabel, Box]) =>
      box.x0 >= bounds.x0 &&
      box.x1 <= bounds.x1 &&
      box.y0 >= bounds.y0 &&
      box.y1 <= bounds.y1 &&
      !boxes.some((b) => overlaps(b, box));
    let fit = options.find(free);
    if (!fit && leaders) {
      // Further out, in eight directions, joined to the point by a leader line.
      for (const reach of [16, 22, 28]) {
        for (const [dx, dy] of [
          [1, 0],
          [-1, 0],
          [0, -1],
          [0, 1],
          [0.7, -0.7],
          [-0.7, -0.7],
          [0.7, 0.7],
          [-0.7, 0.7],
        ] as const) {
          const ex = c.x + dx * reach;
          const ey = c.y + dy * reach;
          const anchor = dx > 0.1 ? 'start' : dx < -0.1 ? 'end' : 'middle';
          const baseline = dy < -0.1 ? ey - 1 : dy > 0.1 ? ey + h * 0.8 : ey + h * 0.35;
          const option = at(
            ex + (anchor === 'start' ? 2 : anchor === 'end' ? -2 : 0),
            baseline,
            anchor,
          );
          if (!free(option)) continue;
          const start = gap * 0.6;
          fit = [
            {
              ...option[0],
              leader: { x1: c.x + dx * start, y1: c.y + dy * start, x2: ex, y2: ey },
            },
            option[1],
          ];
          break;
        }
        if (fit) break;
      }
    }
    if (fit) {
      placed.push(fit[0]);
      boxes.push(fit[1]);
    }
  }
  return placed;
}
