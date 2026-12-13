import { useEffect, useId, useMemo, useState } from 'react';
import { useCards, useSkaterTable } from '../../api/queries';
import type { Catalog, MetricDef } from '../../api/types';
import { CompareChart } from '../../charts/CompareChart';
import { compareTitle } from '../../charts/describe';
import { Marker } from '../../charts/markers';
import { SHAPES } from '../../charts/shapes';
import { ChartFrame } from '../../components/chart/ChartFrame';
import { DataTable, type Column } from '../../components/chart/DataTable';
import { MetricChecklist } from '../../components/controls/MetricChecklist';
import { PlayerCombobox } from '../../components/controls/PlayerCombobox';
import { EmptyState, ErrorState, Loading } from '../../components/status/Status';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import {
  MAX_CARD_METRICS,
  MAX_COMPARE_PLAYERS,
  effectiveMinToi,
  readCompare,
  writeCompare,
} from '../../lib/chartState';
import { formatPercentile, formatValue } from '../../lib/format';
import { useTheme } from '../../theme/useTheme';
import { BaseControls, CatalogGate, ChipList, StudioLayout } from './shared';
import { metricMap } from './options';
import styles from './Studio.module.css';
import { useUrlState } from './useUrlState';

function CompareStudioBody({ catalog }: { catalog: Catalog }) {
  const [state, update] = useUrlState(catalog, readCompare, writeCompare);
  const { chart: theme } = useTheme();
  const chartId = useId();
  const minToi = effectiveMinToi(state, catalog);
  const defs = useMemo(() => metricMap(catalog.metrics.skater), [catalog]);

  // With nobody chosen, open on the season's top two scorers.
  const leaders = useSkaterTable(
    state.players.length === 0
      ? {
          season: state.season,
          situation: state.situation,
          metrics: ['points'],
          sort: 'points',
          order: 'desc',
          limit: 2,
          minToi,
        }
      : null,
  );
  const leaderIds =
    leaders.data?.rows
      .slice(0, 2)
      .map((r) => r.player.id)
      .join(',') ?? '';
  useEffect(() => {
    if (state.players.length === 0 && leaderIds)
      update({ players: leaderIds.split(',').map(Number) });
  }, [state.players.length, leaderIds, update]);

  const query = useCards(
    state.players.length === 0
      ? null
      : {
          season: state.season,
          situation: state.situation,
          ids: state.players,
          metrics: state.metrics,
          minToi,
        },
  );
  // Keep the user's order: it decides each player's colour and marker.
  const cards = useMemo(() => {
    const byId = new Map(query.data?.cards.map((c) => [c.player.id, c]));
    return state.players.flatMap((id) => byId.get(id) ?? []);
  }, [query.data, state.players]);
  // Remember names across requests, so a player missing from a newly chosen season can
  // still be recognised (and removed) when the request for them fails.
  // (State adjusted during render, as React recommends for values derived from props.)
  const [names, setNames] = useState<ReadonlyMap<number, string>>(new Map());
  const [namedFrom, setNamedFrom] = useState(query.data);
  if (query.data !== namedFrom) {
    setNamedFrom(query.data);
    if (query.data)
      setNames(
        new Map([...names, ...query.data.cards.map((c) => [c.player.id, c.player.name] as const)]),
      );
  }
  const full = state.players.length >= MAX_COMPARE_PLAYERS;
  useDocumentTitle(cards.length > 0 ? compareTitle(cards) : 'Compare players');

  const controls = (
    <>
      <div>
        <PlayerCombobox
          label="Add a player"
          season={state.season}
          exclude={state.players}
          disabled={full}
          onSelect={(player) => update({ players: [...state.players, player.id] })}
          hint={
            full
              ? `You are comparing the maximum of ${MAX_COMPARE_PLAYERS}. Remove one to add another.`
              : `Compare up to ${MAX_COMPARE_PLAYERS} players.`
          }
        />
      </div>
      <ChipList
        label="Players being compared"
        items={state.players.map((id, i) => ({
          id: String(id),
          label: names.get(id) ?? `Player ${id}`,
          swatch: (
            <svg className={styles.swatch} viewBox="0 0 14 14" aria-hidden="true" focusable="false">
              <Marker
                shape={SHAPES[i] ?? 'circle'}
                x={7}
                y={7}
                size={11}
                fill={theme.series[i] ?? theme.point}
                ring={theme.surface}
              />
            </svg>
          ),
        }))}
        onRemove={(id) => update({ players: state.players.filter((p) => String(p) !== id) })}
      />
      <BaseControls catalog={catalog} state={state} onChange={update} />
      <MetricChecklist
        legend="Metrics"
        metrics={catalog.metrics.skater}
        selected={state.metrics}
        onChange={(metrics) => update({ metrics })}
        max={MAX_CARD_METRICS}
      />
    </>
  );

  let output;
  if (state.metrics.length === 0) {
    output = (
      <EmptyState title="Choose at least one metric">
        <p>Tick metrics under Settings to compare players on them.</p>
      </EmptyState>
    );
  } else if (query.isError) {
    output = <ErrorState error={query.error} onRetry={() => void query.refetch()} />;
  } else if (leaders.isError) {
    output = <ErrorState error={leaders.error} onRetry={() => void leaders.refetch()} />;
  } else if (
    state.players.length > 0 &&
    cards.length === 0 &&
    !query.isPending &&
    !query.isFetching
  ) {
    output = (
      <EmptyState title="No players to compare">
        <p>
          None of these players played in this season and game state. Search for someone else under
          Settings.
        </p>
      </EmptyState>
    );
  } else if (cards.length === 0 || !query.data) {
    output = <Loading />;
  } else {
    const data = query.data;
    const columns: Column<MetricDef>[] = [
      { key: 'metric', header: 'Metric', rowHeader: true, cell: (def) => def.label },
      ...cards.flatMap((c): Column<MetricDef>[] => {
        const entry = (def: MetricDef) => c.metrics.find((m) => m.id === def.id);
        return [
          {
            key: `${c.player.id}-v`,
            header: `${c.player.name} value`,
            numeric: true,
            cell: (def) => formatValue(entry(def)?.value, def),
          },
          {
            key: `${c.player.id}-p`,
            header: `${c.player.name} percentile`,
            numeric: true,
            cell: (def) => formatPercentile(entry(def)?.percentile),
          },
        ];
      }),
    ];
    output = (
      <ChartFrame
        kind="compare"
        title={`${compareTitle(cards)} ${data.season_label} ${data.situation}`}
        busy={query.isFetching}
        table={
          <DataTable
            caption={`${compareTitle(cards)}, ${data.season_label}, ${data.situation_label}`}
            columns={columns}
            rows={state.metrics.flatMap((id) => defs.get(id) ?? [])}
            rowKey={(def) => def.id}
          />
        }
      >
        {(width) => (
          <CompareChart
            id={chartId}
            cards={cards}
            metricIds={state.metrics}
            metrics={defs}
            width={width}
            theme={theme}
            context={{
              seasonLabel: data.season_label,
              situationLabel: data.situation_label,
              minToi: data.min_toi,
              sources: data.sources,
            }}
          />
        )}
      </ChartFrame>
    );
  }

  return (
    <StudioLayout
      title="Compare players"
      intro="Up to three skaters on one percentile scale. Each player keeps a colour and a marker shape, so the chart reads without colour too."
      controls={controls}
    >
      {output}
    </StudioLayout>
  );
}

export function CompareStudio() {
  return <CatalogGate>{(catalog) => <CompareStudioBody catalog={catalog} />}</CatalogGate>;
}
