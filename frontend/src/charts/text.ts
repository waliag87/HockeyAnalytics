/**
 * SVG text does not wrap, so charts estimate widths from average glyph widths.
 * The factors are measured averages for the two typefaces (em per character).
 */
export const GLYPH = { display: 0.47, body: 0.52 } as const;

export function textWidth(
  text: string,
  fontSize: number,
  face: keyof typeof GLYPH = 'body',
): number {
  return text.length * fontSize * GLYPH[face];
}

/** Greedy word wrap. A single word longer than the line is kept whole. */
export function wrapLines(
  text: string,
  maxWidth: number,
  fontSize: number,
  face: keyof typeof GLYPH = 'body',
): string[] {
  const words = text.split(/\s+/).filter(Boolean);
  const lines: string[] = [];
  let line = '';
  for (const word of words) {
    const candidate = line ? `${line} ${word}` : word;
    if (line && textWidth(candidate, fontSize, face) > maxWidth) {
      lines.push(line);
      line = word;
    } else {
      line = candidate;
    }
  }
  if (line) lines.push(line);
  return lines;
}

/** Shortens text with an ellipsis to fit a width. */
export function truncate(
  text: string,
  maxWidth: number,
  fontSize: number,
  face: keyof typeof GLYPH = 'body',
): string {
  if (textWidth(text, fontSize, face) <= maxWidth) return text;
  const chars = Math.max(1, Math.floor(maxWidth / (fontSize * GLYPH[face])) - 1);
  return `${text.slice(0, chars).trimEnd()}…`;
}
