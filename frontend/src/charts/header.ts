/** Chart header geometry, shared by every chart. */
import { wrapLines } from './text';

export interface HeaderLayout {
  padding: number;
  titleSize: number;
  titleLines: string[];
  subtitleSize: number;
  subtitleLines: string[];
  /** Height of the header block, including padding above it. */
  height: number;
  /** Height of the credit line at the bottom. */
  footer: number;
  /** Credit and wordmark sizes. */
  creditSize: number;
  markSize: number;
}

/** Footer height of a chart in its roomy (non-compact) layout. */
export const FOOTER_HEIGHT = 48;

export interface HeaderOptions {
  /**
   * A tight header for wide, fixed-height artboards (16:9), where every pixel the
   * header takes comes out of the plot: smaller title, the subtitles run together
   * on one line, and a slimmer credit line.
   */
  compact?: boolean;
}

/** True when a fixed artboard is wide enough that the header should be compact. */
export function wantsCompactHeader(width: number, height: number | undefined): boolean {
  return height !== undefined && height < width * 0.75;
}

/** Lays out the chart title and subtitle for a given width. */
export function headerLayout(
  width: number,
  title: string,
  subtitles: readonly string[],
  { compact = false }: HeaderOptions = {},
): HeaderLayout {
  const narrow = width < 560;
  const padding = compact ? 20 : narrow ? 16 : 28;
  const titleSize = compact ? 30 : narrow ? 30 : 40;
  const subtitleSize = compact ? 14 : narrow ? 14 : 15;
  const inner = width - padding * 2;
  const titleLines = wrapLines(title, inner, titleSize, 'display');
  const lines = compact ? [subtitles.filter(Boolean).join(' · ')] : subtitles;
  const subtitleLines = lines.flatMap((s) => wrapLines(s, inner, subtitleSize));
  const height =
    padding +
    (compact ? 10 : 14) +
    titleLines.length * titleSize * 1.02 +
    (compact ? 4 : 8) +
    subtitleLines.length * subtitleSize * 1.45 +
    (compact ? 6 : 12);
  return {
    padding,
    titleSize,
    titleLines,
    subtitleSize,
    subtitleLines,
    height: Math.ceil(height),
    footer: compact ? 30 : FOOTER_HEIGHT,
    creditSize: compact ? 12 : 13,
    markSize: compact ? 15 : 17,
  };
}
