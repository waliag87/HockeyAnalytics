/** Turns API tables into leaderboard rows. */
import type { Entity, MetricDef, SkaterTable, TeamTable } from '../../api/types';
import type { LeaderboardRow } from '../../charts/LeaderboardChart';
import { midSentence } from '../../lib/format';

/** The rows to draw, best first by the chosen order, without missing values. */
export function leaderboardRows(
  entity: Entity,
  data: SkaterTable | TeamTable | undefined,
  metric: string,
  order: 'asc' | 'desc',
  count: number,
): LeaderboardRow[] {
  if (!data) return [];
  const rows: LeaderboardRow[] = (
    entity === 'teams'
      ? (data as TeamTable).rows.map((r) => ({
          id: r.team.code,
          name: r.team.name,
          detail: r.team.code,
          value: r.values[metric],
        }))
      : (data as SkaterTable).rows.map((r) => ({
          id: String(r.player.id),
          name: r.player.name,
          detail: `${r.player.team}, ${r.player.position}`,
          value: r.values[metric],
        }))
  ).flatMap((r) => (r.value == null ? [] : [{ ...r, value: r.value }]));
  // Teams arrive unsorted; skaters arrive sorted already, and sorting again is harmless.
  rows.sort((a, b) => (order === 'asc' ? a.value - b.value : b.value - a.value));
  return rows.slice(0, count);
}

/** "Highest points per 60", "Lowest expected goals against per 60". */
export function leaderboardTitle(def: MetricDef, order: 'asc' | 'desc'): string {
  return `${order === 'desc' ? 'Highest' : 'Lowest'} ${midSentence(def.label)}`;
}
