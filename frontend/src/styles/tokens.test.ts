import { contrastRatio } from '../lib/color';
import css from './tokens.css?raw';

function block(selector: string): Record<string, string> {
  const start = css.indexOf(selector);
  const body = css.slice(css.indexOf('{', start) + 1, css.indexOf('}', start));
  return Object.fromEntries(
    [...body.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})/gi)].map((m) => [m[1]!, m[2]!]),
  );
}

const themes = {
  light: block(':root {'),
  dark: block(":root[data-theme='dark']"),
};

describe.each(Object.entries(themes))('%s theme tokens', (_name, t) => {
  it.each([
    ['ink', 'ice'],
    ['ink', 'surface'],
    ['ink', 'surface-raised'],
    ['ink-2', 'ice'],
    ['ink-2', 'surface'],
    ['ink-2', 'surface-raised'],
    ['blueline', 'ice'],
    ['blueline', 'surface'],
    ['blueline-ink', 'blueline'],
    ['redline', 'surface'],
    ['danger', 'surface'],
    ['ink', 'blueline-wash'],
  ])('text %s on %s meets WCAG AA (4.5:1)', (fg, bg) => {
    expect(contrastRatio(t[fg]!, t[bg]!)).toBeGreaterThanOrEqual(4.5);
  });

  it.each([
    ['line-strong', 'surface'],
    ['line-strong', 'ice'],
    ['focus', 'surface'],
    ['focus', 'ice'],
  ])('control boundary %s on %s meets WCAG 1.4.11 (3:1)', (fg, bg) => {
    expect(contrastRatio(t[fg]!, t[bg]!)).toBeGreaterThanOrEqual(3);
  });
});

it('declares identical dark values for the toggle and the media query', () => {
  const media = css.slice(css.indexOf('@media (prefers-color-scheme: dark)'));
  for (const [name, value] of Object.entries(themes.dark)) {
    expect(media).toContain(`--${name}: ${value}`);
  }
});
