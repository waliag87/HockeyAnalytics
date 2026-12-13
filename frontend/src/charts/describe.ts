/**
 * Titles and text alternatives for charts. Each chart's SVG carries a <desc> built
 * here, so screen-reader users get the chart's main finding, not just its shape.
 */
import type { Card, MetricDef } from '../api/types';
import { formatValue, ordinal } from '../lib/format';
import type { LeaderboardRow } from './LeaderboardChart';
import type { CardContext } from './PercentileCard';
import { POSITION_NOUN } from './positions';
import type { ScatterPoint } from './ScatterChart';

/** Axes for lower-is-better metrics run backwards, so "better" is always up and right. */
export const isReversed = (def: MetricDef): boolean => def.polarity === 'lower_is_better';

export function compareTitle(cards: readonly Card[]): string {
  const names = cards.map((c) => c.player.name);
  return names.length <= 1
    ? (names[0] ?? 'Compare players')
    : `${names.slice(0, -1).join(', ')} vs ${names.at(-1)}`;
}

export function compareSummary(
  cards: readonly Card[],
  metricIds: readonly string[],
  metrics: ReadonlyMap<string, MetricDef>,
): string {
  const wins = cards.map(() => 0);
  for (const id of metricIds) {
    const values = cards.map((c) => c.metrics.find((m) => m.id === id)?.percentile ?? null);
    const best = Math.max(...values.map((v) => v ?? -1));
    if (best < 0) continue;
    values.forEach((v, i) => {
      if (v === best) wins[i] = (wins[i] ?? 0) + 1;
    });
  }
  const tally = cards
    .map((c, i) => `${c.player.name} ranks highest on ${wins[i]} of ${metricIds.length}`)
    .join('; ');
  const first = metricIds[0];
  const detail = first
    ? ` On ${metrics.get(first)?.label ?? first}: ${cards
        .map((c) => {
          const p = c.metrics.find((m) => m.id === first)?.percentile;
          return `${c.player.name} ${p === null || p === undefined ? 'unranked' : `${ordinal(p)} percentile`}`;
        })
        .join(', ')}.`
    : '';
  return `Percentile comparison. ${tally}.${detail}`;
}

export function cardSubtitles(card: Card, context: CardContext): string[] {
  const lines = [
    `${card.team_name} ${POSITION_NOUN[card.player.position]}, ${context.seasonLabel} regular season, ${context.situationLabel}.`,
    `Percentiles among ${card.peers} ${card.peer_group_label} with at least ${context.minToi} minutes. ${card.games_played} games, ${Math.round(card.toi_minutes)} minutes played.`,
  ];
  if (!card.meets_minimum)
    lines.push('Below the ice-time minimum, so these ranks rest on a small sample.');
  return lines;
}

export function cardSummary(card: Card, metrics: ReadonlyMap<string, MetricDef>): string {
  const ranked = card.metrics.filter((m) => m.percentile !== null);
  if (ranked.length === 0) return `${card.player.name} has no ranked metrics for this selection.`;
  const sorted = [...ranked].sort((a, b) => (b.percentile ?? 0) - (a.percentile ?? 0));
  const describe = (m: (typeof ranked)[number]) =>
    `${metrics.get(m.id)?.label ?? m.id} (${ordinal(m.percentile ?? 0)} percentile)`;
  const best = sorted.slice(0, 2).map(describe).join(' and ');
  const worst = sorted.at(-1);
  return `${card.player.name} percentile card. Strongest: ${best}. Weakest: ${worst ? describe(worst) : 'none'}. Compared with ${card.peers} ${card.peer_group_label}.`;
}

export function axisTitle(def: MetricDef, axis: 'x' | 'y'): string {
  const direction = axis === 'x' ? 'right' : 'up';
  return isReversed(def)
    ? `${def.label} (${def.short_label}), reversed so better is ${direction}`
    : `${def.label} (${def.short_label})`;
}

export function quadrantCaptions(xDef: MetricDef, yDef: MetricDef) {
  if (xDef.polarity === 'neutral' || yDef.polarity === 'neutral') return null;
  return {
    topRight: 'Better on both',
    topLeft: `Better ${yDef.short_label} only`,
    bottomRight: `Better ${xDef.short_label} only`,
    bottomLeft: 'Worse on both',
  };
}

export function scatterSummary(
  points: readonly ScatterPoint[],
  xDef: MetricDef,
  yDef: MetricDef,
): string {
  if (points.length === 0) return 'No data points match these filters.';
  const best = (key: 'xPct' | 'yPct') =>
    points.reduce((a, b) => ((b[key] ?? -1) > (a[key] ?? -1) ? b : a));
  const bx = best('xPct');
  const by = best('yPct');
  return `Scatter plot of ${points.length} points: ${xDef.label} across, ${yDef.label} up. Best ${xDef.short_label}: ${bx.name} (${formatValue(bx.x, xDef)}). Best ${yDef.short_label}: ${by.name} (${formatValue(by.y, yDef)}).`;
}

export function leaderboardSummary(
  rows: readonly LeaderboardRow[],
  def: MetricDef,
  ascending: boolean,
): string {
  const first = rows[0];
  const last = rows.at(-1);
  if (!first || !last) return 'No rows match these filters.';
  return `${ascending ? 'Lowest' : 'Highest'} ${rows.length} by ${def.label}. First: ${first.name}, ${formatValue(first.value, def)}. Number ${rows.length}: ${last.name}, ${formatValue(last.value, def)}.`;
}
