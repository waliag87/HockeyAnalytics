/** Colour math: WCAG contrast and the percentile scale used by player cards. */
import { interpolateLab } from 'd3-interpolate';
import { scaleLinear } from 'd3-scale';

function channels(hex: string): [number, number, number] {
  const match = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!match?.[1]) throw new Error(`Expected a #rrggbb colour, got "${hex}"`);
  const n = parseInt(match[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Relative luminance as defined by WCAG 2. */
export function luminance(hex: string): number {
  const [r, g, b] = channels(hex).map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast ratio between two colours, from 1 to 21. */
export function contrastRatio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

/** Picks whichever of two inks reads better on a background. */
export function readableInk(background: string, dark: string, light: string): string {
  return contrastRatio(background, dark) >= contrastRatio(background, light) ? dark : light;
}

/**
 * Diverging percentile scale: blue for low, neutral at the median, red for high.
 * `stops` are the colours at percentiles 0, 25, 50, 75 and 100.
 */
export function percentileScale(stops: readonly string[]): (percentile: number) => string {
  const scale = scaleLinear<string>()
    .domain([0, 25, 50, 75, 100])
    .range([...stops])
    .interpolate(interpolateLab)
    .clamp(true);
  return (p) => scale(p);
}
