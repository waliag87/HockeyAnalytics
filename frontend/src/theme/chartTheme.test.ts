import { contrastRatio } from '../lib/color';
import { darkChartTheme, lightChartTheme } from './chartTheme';

describe.each([lightChartTheme, darkChartTheme])('$mode chart theme', (t) => {
  it('keeps chart text at WCAG AA contrast', () => {
    expect(contrastRatio(t.ink, t.surface)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(t.ink2, t.surface)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(t.highlight, t.surface)).toBeGreaterThanOrEqual(4.5);
  });

  it('keeps unlabelled marks at 3:1 against the surface', () => {
    expect(contrastRatio(t.point, t.surface)).toBeGreaterThanOrEqual(3);
    expect(contrastRatio(t.series[0], t.surface)).toBeGreaterThanOrEqual(3);
  });

  it('keeps the extremes of the percentile scale visible', () => {
    expect(contrastRatio(t.diverging[0], t.surface)).toBeGreaterThanOrEqual(3);
    expect(contrastRatio(t.diverging[4], t.surface)).toBeGreaterThanOrEqual(3);
  });
});
