import type { ChartKind } from '../../api/account';

/** How each studio is named next to a saved chart. */
export const KIND_LABEL: Record<ChartKind, string> = {
  card: 'Player card',
  compare: 'Comparison',
  scatter: 'Scatter plot',
  leaderboard: 'Leaderboard',
  builder: 'Chart builder',
};
