import type { Column } from '../../components/chart/DataTable';
import { DataTable } from '../../components/chart/DataTable';
import { formatPercentile, formatValue } from '../../lib/format';
import type { TrendData } from '../../builder/charts/model';
import type { Entry, Frame } from '../../builder/data';
import type { ResolvedMetric } from '../../builder/formula';
import type { BuilderSpec } from '../../builder/spec';
import { formatPlotted } from '../../builder/charts/common';

interface Props {
  spec: BuilderSpec;
  title: string;
  slots: readonly ResolvedMetric[];
  frame: Frame | undefined;
  trend: TrendData | null;
  main: ResolvedMetric;
}

interface TrendRow {
  key: string;
  name: string;
  season: string;
  value: number | null;
}

/** The accessible twin of a builder chart: every plotted row, values and percentiles. */
export function BuilderTable({ spec, title, slots, frame, trend, main }: Props) {
  if (spec.chart === 'trend') {
    const rows: TrendRow[] = (trend?.lines ?? []).flatMap((l) =>
      (trend?.seasons ?? []).map((s, i) => ({
        key: `${l.id}-${s.id}`,
        name: l.name,
        season: s.label,
        value: l.values[i] ?? null,
      })),
    );
    return (
      <DataTable<TrendRow>
        caption={title}
        rowKey={(r) => r.key}
        rows={rows}
        columns={[
          {
            key: 'name',
            header: spec.entity === 'teams' ? 'Team' : 'Player',
            rowHeader: true,
            cell: (r) => r.name,
          },
          { key: 'season', header: 'Season', cell: (r) => r.season },
          {
            key: 'value',
            header:
              spec.scale === 'percentile'
                ? `${main.def.short_label} percentile`
                : main.def.short_label,
            title: main.def.label,
            numeric: true,
            cell: (r) => formatPlotted(r.value, main, spec.scale),
          },
        ]}
      />
    );
  }
  const columns: Column<Entry>[] = [
    {
      key: 'name',
      header: spec.entity === 'teams' ? 'Team' : 'Player',
      rowHeader: true,
      cell: (e) => e.name,
    },
    ...(spec.entity === 'skaters'
      ? [{ key: 'detail', header: 'Team and position', cell: (e: Entry) => e.detail }]
      : []),
    ...slots.flatMap((s): Column<Entry>[] => [
      {
        key: s.id,
        header: s.def.short_label,
        title: s.def.label,
        numeric: true,
        cell: (e) => formatValue(e.values[s.id], s.def),
      },
      {
        key: `${s.id}-pct`,
        header: `${s.def.short_label} percentile`,
        numeric: true,
        cell: (e) => formatPercentile(e.percentiles[s.id]),
      },
    ]),
  ];
  const cmp = (a: Entry, b: Entry) =>
    (b.percentiles[main.id] ?? -1) - (a.percentiles[main.id] ?? -1);
  return (
    <DataTable<Entry>
      caption={title}
      rowKey={(e) => e.id}
      rows={[...(frame?.entries ?? [])].sort(cmp)}
      columns={columns}
    />
  );
}
