/**
 * Concrete colours for charts. Charts are drawn as self-contained SVG (so exports look
 * identical to the screen), which is why they take literal colours rather than CSS
 * variables. Series and diverging values come from the validated dataviz palette; see
 * chartTheme.test.ts for the contrast checks.
 */
export type ThemeMode = 'light' | 'dark';

export interface ChartTheme {
  readonly mode: ThemeMode;
  readonly surface: string;
  readonly ink: string;
  readonly ink2: string;
  readonly grid: string;
  readonly axis: string;
  readonly track: string;
  /** Context marks: everything that is not the subject. */
  readonly point: string;
  /** Single-series bars. */
  readonly bar: string;
  readonly highlight: string;
  readonly rule: string;
  /**
   * Categorical slots 1–4 (red line, blue line, crease teal, penalty-box amber),
   * assigned in order to focused entities, compared players, positions and trend
   * lines. Validated for colour-vision deficiency; each slot also has a marker shape.
   */
  readonly series: readonly [string, string, string, string];
  /** Colours at percentiles 0, 25, 50, 75, 100. */
  readonly diverging: readonly [string, string, string, string, string];
  readonly fontDisplay: string;
  readonly fontBody: string;
}

const fonts = {
  fontDisplay: "'Big Shoulders Display', 'Arial Narrow', sans-serif",
  // Barlow Semi Condensed: open zeros and tabular figures, narrow enough for dense labels.
  fontBody: "'Barlow Semi Condensed', 'Arial Narrow', system-ui, sans-serif",
};

export const lightChartTheme: ChartTheme = {
  mode: 'light',
  surface: '#ffffff',
  ink: '#0e2034',
  ink2: '#44566b',
  grid: '#e3e9ef',
  axis: '#a9b6c3',
  track: '#edf1f5',
  point: '#7d8fa1',
  bar: '#2b4c7e',
  highlight: '#c21f3a',
  rule: '#c21f3a',
  series: ['#c21f3a', '#1b4fb8', '#00897a', '#a86200'],
  diverging: ['#1757ac', '#6aabf1', '#c9d0d8', '#f0868a', '#c8102e'],
  ...fonts,
};

export const darkChartTheme: ChartTheme = {
  mode: 'dark',
  surface: '#112338',
  ink: '#e6eef6',
  ink2: '#a3b3c4',
  grid: '#1f344c',
  axis: '#4a6078',
  track: '#1a2f48',
  point: '#7189a3',
  bar: '#6f8fbd',
  highlight: '#ff7a8c',
  rule: '#ff7a8c',
  series: ['#ec5d76', '#5f97f0', '#14a08c', '#cc8716'],
  diverging: ['#5ea0ff', '#3f7fe0', '#56657a', '#e0566c', '#ff6b80'],
  ...fonts,
};

export function chartTheme(mode: ThemeMode): ChartTheme {
  return mode === 'dark' ? darkChartTheme : lightChartTheme;
}
