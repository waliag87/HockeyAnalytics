/** Turns API tables into scatter points. */
import type { Entity, MetricDef, MetricValues, SkaterTable, TeamTable } from '../../api/types';
import type { ScatterPoint } from '../../charts/ScatterChart';
import { midSentence } from '../../lib/format';

interface Source {
  id: string;
  label: string;
  name: string;
  detail: string;
  values: MetricValues;
  percentiles: MetricValues;
}

/** "Connor McDavid" → "McDavid"; "Jesperi Kotkaniemi" → "Kotkaniemi". */
export function surname(name: string): string {
  const space = name.indexOf(' ');
  return space === -1 ? name : name.slice(space + 1);
}

function sources(entity: Entity, data: SkaterTable | TeamTable): Source[] {
  if (entity === 'teams') {
    return (data as TeamTable).rows.map((r) => ({
      id: r.team.code,
      label: r.team.code,
      name: r.team.name,
      detail: r.team.division ? `${r.team.division} Division` : r.team.code,
      values: r.values,
      percentiles: r.percentiles,
    }));
  }
  return (data as SkaterTable).rows.map((r) => ({
    id: String(r.player.id),
    label: surname(r.player.name),
    name: r.player.name,
    detail: `${r.player.team}, ${r.player.position}`,
    values: r.values,
    percentiles: r.percentiles,
  }));
}

/** Points with both values present; rows missing either metric are left out. */
export function scatterPoints(
  entity: Entity,
  data: SkaterTable | TeamTable | undefined,
  x: string,
  y: string,
): ScatterPoint[] {
  if (!data) return [];
  return sources(entity, data).flatMap((r) => {
    const xv = r.values[x];
    const yv = r.values[y];
    if (xv == null || yv == null) return [];
    return [
      {
        id: r.id,
        label: r.label,
        name: r.name,
        detail: r.detail,
        x: xv,
        y: yv,
        xPct: r.percentiles[x] ?? null,
        yPct: r.percentiles[y] ?? null,
      },
    ];
  });
}

/** "Expected goals against per 60 and expected goals for per 60". */
export function scatterTitle(xDef: MetricDef, yDef: MetricDef): string {
  return `${yDef.label} and ${midSentence(xDef.label)}`;
}
