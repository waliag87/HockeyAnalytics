/**
 * Geometry for the row-based builder charts (ranked bars and the percentile grid),
 * kept free of React so the builder page can ask how many rows an artboard holds
 * before it draws anything: what you see in a fixed artboard is what downloads.
 */
import type { HeaderLayout } from '../../charts/header';
import { textWidth, wrapLines } from '../../charts/text';
import type { Entry } from '../data';
import type { ResolvedMetric } from '../formula';
import type { BarRow } from './model';

/** The smallest row a fixed artboard may squeeze a bar or grid row into. */
export const MIN_BAR_ROW = 14;
export const MIN_GRID_ROW = 17;
/** Narrow layouts show at most this many grid columns; the rest stay in the data table. */
export const NARROW_GRID_COLUMNS = 4;

const BAR_GAP = 14;

export interface BarGeometry {
  /** Names sit above the bars instead of beside them. */
  stacked: boolean;
  top: number;
  rowHeight: number;
  barHeight: number;
  /** Extra space before each row, marking a jump in rank. */
  gaps: number[];
  offsets: number[];
  bodyHeight: number;
  height: number;
}

function barTop(header: HeaderLayout): number {
  return header.height + 30;
}

export function barGeometry(
  width: number,
  height: number | undefined,
  header: HeaderLayout,
  rows: readonly BarRow[],
): BarGeometry {
  const stacked = width < 480;
  const top = barTop(header);
  const gaps = rows.map((r, i): number =>
    i > 0 && Math.abs(r.rank - (rows[i - 1]?.rank ?? 0)) > 1 ? BAR_GAP : 0,
  );
  const offsets = gaps.map((_, i) => gaps.slice(0, i + 1).reduce((a, b) => a + b, 0));
  const totalGaps = offsets.at(-1) ?? 0;
  const room = height === undefined ? null : height - top - 16 - header.footer - totalGaps;
  const rowHeight = stacked
    ? 46
    : room === null
      ? 32
      : Math.min(34, Math.max(MIN_BAR_ROW, room / Math.max(rows.length, 1)));
  const barHeight = stacked ? 14 : Math.max(6, Math.round(rowHeight * 0.58));
  const bodyHeight = rows.length * rowHeight + totalGaps;
  return {
    stacked,
    top,
    rowHeight,
    barHeight,
    gaps,
    offsets,
    bodyHeight,
    height: height ?? top + bodyHeight + 16 + header.footer,
  };
}

/** How many rows of bars fit in a fixed artboard, with `extraGaps` rank jumps. */
export function barCapacity(height: number, header: HeaderLayout, extraGaps = 0): number {
  const room = height - barTop(header) - 16 - header.footer - extraGaps * BAR_GAP;
  return Math.max(3, Math.floor(room / MIN_BAR_ROW));
}

export interface GridGeometry {
  narrow: boolean;
  /** The columns drawn; narrow layouts drop the rest. */
  columns: readonly ResolvedMetric[];
  hiddenColumns: number;
  showDetail: boolean;
  nameWidth: number;
  gridLeft: number;
  cellW: number;
  columnFont: number;
  columnLines: string[][];
  legendTop: number;
  gridTop: number;
  rowH: number;
  gridBottom: number;
  height: number;
}

function gridFrame(
  width: number,
  header: HeaderLayout,
  rows: readonly Entry[],
  slots: readonly ResolvedMetric[],
) {
  const narrow = width < 560;
  const columns = narrow ? slots.slice(0, NARROW_GRID_COLUMNS) : slots;
  const pad = header.padding;
  const showDetail = rows.some((r) => r.position !== null) && !narrow;
  // Names take what they need, up to 30% of the width (a third on narrow screens).
  const nameWidth = Math.min(
    width * (narrow ? 0.34 : 0.3),
    Math.max(
      90,
      ...rows.map((r) => textWidth(showDetail ? `${r.name} ${r.team}` : r.name, 14) + 14),
    ),
  );
  const gridLeft = pad + nameWidth;
  const cellW = (width - pad - gridLeft) / Math.max(1, columns.length);
  const columnFont = 12;
  const columnLines = columns.map((s) =>
    wrapLines(s.def.short_label, cellW - 6, columnFont).slice(0, 3),
  );
  const columnHeight = Math.max(1, ...columnLines.map((l) => l.length)) * (columnFont + 3);
  const legendTop = header.height + 6;
  const gridTop = legendTop + 34 + columnHeight + 8;
  // A line under the grid names the columns a narrow layout left out.
  const below = 18 + (columns.length < slots.length ? 20 : 0);
  return {
    narrow,
    columns,
    hiddenColumns: slots.length - columns.length,
    showDetail,
    nameWidth,
    gridLeft,
    cellW,
    columnFont,
    columnLines,
    legendTop,
    gridTop,
    below,
  };
}

export function gridGeometry(
  width: number,
  height: number | undefined,
  header: HeaderLayout,
  rows: readonly Entry[],
  slots: readonly ResolvedMetric[],
): GridGeometry {
  const frame = gridFrame(width, header, rows, slots);
  const natural = frame.narrow ? 30 : 34;
  const rowH =
    height === undefined
      ? natural
      : Math.min(
          natural,
          Math.max(
            MIN_GRID_ROW,
            (height - frame.gridTop - frame.below - header.footer) / Math.max(rows.length, 1),
          ),
        );
  const gridBottom = frame.gridTop + rows.length * rowH;
  return {
    ...frame,
    rowH,
    gridBottom,
    height: height ?? gridBottom + frame.below + header.footer,
  };
}

/** How many grid rows fit in a fixed artboard. */
export function gridCapacity(
  width: number,
  height: number,
  header: HeaderLayout,
  rows: readonly Entry[],
  slots: readonly ResolvedMetric[],
): number {
  const frame = gridFrame(width, header, rows, slots);
  return Math.max(
    3,
    Math.floor((height - frame.gridTop - frame.below - header.footer) / MIN_GRID_ROW),
  );
}

/**
 * Zero-based bars only say something when zero is a meaningful baseline. When every
 * value sits far from zero (goals against per 60 runs 2.1 to 2.6), equal-looking bars
 * would hide the ranking, so the chart becomes a ranked dot plot on a trimmed axis.
 */
export function prefersDots(values: readonly number[], percentile: boolean): boolean {
  if (percentile || values.length < 2) return false;
  const lo = Math.min(...values);
  const hi = Math.max(...values);
  if (lo < 0 && hi > 0) return false;
  const [near, far] = lo >= 0 ? [lo, hi] : [-hi, -lo];
  return far > 0 && near / far > 0.7;
}
