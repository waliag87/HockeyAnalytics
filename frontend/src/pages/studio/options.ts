/** Pure helpers shared by the studio pages. */
import type { Catalog, MetricDef, PositionFilter, Situation } from '../../api/types';
import type { Option, OptionGroup } from '../../components/controls/fields';

export function metricMap(defs: readonly MetricDef[]): Map<string, MetricDef> {
  return new Map(defs.map((d) => [d.id, d]));
}

/** Metric options grouped by category, for a select. */
export function metricGroups(defs: readonly MetricDef[]): OptionGroup<string>[] {
  const groups = new Map<string, Option<string>[]>();
  for (const d of defs) {
    groups.set(d.category_label, [
      ...(groups.get(d.category_label) ?? []),
      { value: d.id, label: d.label },
    ]);
  }
  return [...groups].map(([label, options]) => ({ label, options }));
}

export const POSITION_OPTIONS: Option<PositionFilter>[] = [
  { value: 'all', label: 'All skaters' },
  { value: 'F', label: 'Forwards' },
  { value: 'D', label: 'Defenders' },
  { value: 'C', label: 'Centres' },
  { value: 'L', label: 'Left wingers' },
  { value: 'R', label: 'Right wingers' },
];

export const POSITION_PHRASE: Record<PositionFilter, string> = {
  all: 'skaters',
  F: 'forwards',
  D: 'defenders',
  C: 'centres',
  L: 'left wingers',
  R: 'right wingers',
};

export function situationLabel(catalog: Catalog, situation: Situation): string {
  return catalog.situations.find((s) => s.id === situation)?.label ?? situation;
}
