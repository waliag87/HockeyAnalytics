import type { MetricDef } from '../../api/types';
import type { OptionGroup } from '../../components/controls/fields';
import { metricGroups } from '../../pages/studio/options';
import { parseFormula, resolveMetric } from '../formula';

/** Catalog metrics by category, plus the current formula (if any) in its own group. */
export function metricOptions(
  defs: readonly MetricDef[],
  current: readonly string[],
): OptionGroup<string>[] {
  const custom = [...new Set(current)]
    .filter((id) => parseFormula(id))
    .map((id) => resolveMetric(id, defs))
    .filter((m) => m !== null)
    .map((m) => ({ value: m.id, label: m.def.label }));
  const groups = metricGroups(defs);
  return custom.length > 0 ? [{ label: 'Your formulas', options: custom }, ...groups] : groups;
}
