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
}

export const FOOTER_HEIGHT = 48;

/** Lays out the chart title and subtitle for a given width. */
export function headerLayout(
  width: number,
  title: string,
  subtitles: readonly string[],
): HeaderLayout {
  const narrow = width < 560;
  const padding = narrow ? 16 : 28;
  const titleSize = narrow ? 30 : 40;
  const subtitleSize = narrow ? 14 : 15;
  const inner = width - padding * 2;
  const titleLines = wrapLines(title, inner, titleSize, 'display');
  const subtitleLines = subtitles.flatMap((s) => wrapLines(s, inner, subtitleSize));
  const height =
    padding +
    14 +
    titleLines.length * titleSize * 1.02 +
    8 +
    subtitleLines.length * subtitleSize * 1.45 +
    12;
  return { padding, titleSize, titleLines, subtitleSize, subtitleLines, height: Math.ceil(height) };
}
