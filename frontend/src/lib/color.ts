/** Colour math: WCAG contrast and the percentile scale used by player cards. */
import { interpolateLab } from 'd3-interpolate';
import { scaleLinear } from 'd3-scale';

/** Red, green and blue from `#rrggbb` or `rgb(r, g, b)` (what d3 interpolators return). */
function channels(colour: string): [number, number, number] {
  const text = colour.trim();
  const hex = /^#?([0-9a-f]{6})$/i.exec(text);
  if (hex?.[1]) {
    const n = parseInt(hex[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  const rgb = /^rgb\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*\)$/i.exec(text);
  if (rgb) return [Number(rgb[1]), Number(rgb[2]), Number(rgb[3])];
  throw new Error(`Expected a #rrggbb or rgb() colour, got "${colour}"`);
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
 * `stops` are the colours at percentiles 0, 25, 50, 75 and 100, interpolated in Lab:
 * HCL would swing the red half through purple on its way to the grey midpoint.
 */
export function percentileScale(stops: readonly string[]): (percentile: number) => string {
  const scale = scaleLinear<string>()
    .domain([0, 25, 50, 75, 100])
    .range([...stops])
    .interpolate(interpolateLab)
    .clamp(true);
  return (p) => scale(p);
}

/**
 * A series colour adjusted, if needed, to read as text on a surface (at least 4.5:1),
 * by mixing it toward the theme's ink: end labels keep their line's hue.
 */
export function textSafe(colour: string, surface: string, ink: string, target = 4.5): string {
  if (contrastRatio(colour, surface) >= target) return colour;
  const mix = interpolateLab(colour, ink);
  for (let t = 0.1; t < 1; t += 0.1) {
    const candidate = mix(t);
    if (contrastRatio(candidate, surface) >= target) return candidate;
  }
  return ink;
}
