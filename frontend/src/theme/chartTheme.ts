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
  readonly point: string;
  readonly highlight: string;
  readonly rule: string;
  /** Categorical slots 1–3, for up to three compared players. */
  readonly series: readonly [string, string, string];
  /** Colours at percentiles 0, 25, 50, 75, 100. */
  readonly diverging: readonly [string, string, string, string, string];
  readonly fontDisplay: string;
  readonly fontBody: string;
}

const fonts = {
  fontDisplay: "'Big Shoulders Display', 'Arial Narrow', sans-serif",
  fontBody:
    "'Atkinson Hyperlegible Next Variable', 'Atkinson Hyperlegible Next', system-ui, sans-serif",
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
  highlight: '#c21f3a',
  rule: '#c21f3a',
  series: ['#257de0', '#f47230', '#00b894'],
  diverging: ['#1757ac', '#6aabf1', '#aab3bd', '#f0868a', '#c8102e'],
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
  highlight: '#ff7a8c',
  rule: '#ff7a8c',
  series: ['#338ced', '#e76624', '#00a888'],
  diverging: ['#5ea0ff', '#3a6fb8', '#5a6a7d', '#c2485c', '#ff5a70'],
  ...fonts,
};

export function chartTheme(mode: ThemeMode): ChartTheme {
  return mode === 'dark' ? darkChartTheme : lightChartTheme;
}
