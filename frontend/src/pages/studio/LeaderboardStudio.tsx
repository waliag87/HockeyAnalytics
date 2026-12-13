import { useId, useMemo } from 'react';
import { useSkaterTable, useTeamTable } from '../../api/queries';
import type { Catalog, Entity } from '../../api/types';
import { LeaderboardChart, type LeaderboardRow } from '../../charts/LeaderboardChart';
import { ChartFrame } from '../../components/chart/ChartFrame';
import { DataTable } from '../../components/chart/DataTable';
import { SegmentedField, SelectField } from '../../components/controls/fields';
import { EmptyState, ErrorState, Loading } from '../../components/status/Status';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import {
  LEADERBOARD_SIZES,
  effectiveMinToi,
  metricsFor,
  readLeaderboard,
  writeLeaderboard,
} from '../../lib/chartState';
import { formatValue } from '../../lib/format';
import { useTheme } from '../../theme/useTheme';
import { leaderboardRows, leaderboardTitle } from './leaderboardData';
import { POSITION_OPTIONS, POSITION_PHRASE, metricGroups, situationLabel } from './options';
import { BaseControls, CatalogGate, StudioLayout } from './shared';
import { useUrlState } from './useUrlState';

function LeaderboardStudioBody({ catalog }: { catalog: Catalog }) {
  const [state, update] = useUrlState(catalog, readLeaderboard, writeLeaderboard);
  const { chart: theme } = useTheme();
  const chartId = useId();
  const minToi = effectiveMinToi(state, catalog);
  const defs = metricsFor(catalog, state.entity);
  const def = defs.find((d) => d.id === state.metric);
  const isTeams = state.entity === 'teams';

  const teamQuery = useTeamTable(
    isTeams ? { season: state.season, situation: state.situation, metrics: [state.metric] } : null,
  );
  const skaterQuery = useSkaterTable(
    isTeams
      ? null
      : {
          season: state.season,
          situation: state.situation,
          metrics: [state.metric],
          position: state.position,
          ...(state.team ? { teams: [state.team] } : {}),
          minToi,
          sort: state.metric,
          order: state.order,
          limit: state.count,
        },
  );
  const query = isTeams ? teamQuery : skaterQuery;
  const rows = useMemo(
    () => leaderboardRows(state.entity, query.data, state.metric, state.order, state.count),
    [state.entity, query.data, state.metric, state.order, state.count],
  );
  useDocumentTitle(def ? leaderboardTitle(def, state.order) : 'Leaderboard');

  const controls = (
    <>
      <SegmentedField<Entity>
        legend="Rank"
        value={state.entity}
        onChange={(entity) => update({ entity, metric: '', team: null })}
        options={[
          { value: 'skaters', label: 'Skaters' },
          { value: 'teams', label: 'Teams' },
        ]}
      />
      <SelectField
        label="Metric"
        value={state.metric}
        onChange={(metric) => update({ metric })}
        groups={metricGroups(defs)}
      />
      <SegmentedField<'desc' | 'asc'>
        legend="Order"
        value={state.order}
        onChange={(order) => update({ order })}
        options={[
          { value: 'desc', label: 'Highest first' },
          { value: 'asc', label: 'Lowest first' },
        ]}
      />
      <SelectField
        label="Show"
        value={String(state.count)}
        onChange={(n) => update({ count: Number(n) })}
        options={LEADERBOARD_SIZES.map((n) => ({ value: String(n), label: `Top ${n}` }))}
      />
      <BaseControls catalog={catalog} state={state} onChange={update} showMinToi={!isTeams} />
      {!isTeams && (
        <>
          <SelectField
            label="Positions"
            value={state.position}
            onChange={(position) => update({ position })}
            options={POSITION_OPTIONS}
          />
          <SelectField
            label="Team"
            value={state.team ?? ''}
            onChange={(team) => update({ team: team || null })}
            options={[
              { value: '', label: 'All teams' },
              ...catalog.teams.map((t) => ({ value: t.code, label: t.name })),
            ]}
          />
        </>
      )}
    </>
  );

  let output;
  if (!def) {
    output = <Loading />;
  } else if (query.isError) {
    output = <ErrorState error={query.error} onRetry={() => void query.refetch()} />;
  } else if (!query.data) {
    output = <Loading />;
  } else if (rows.length === 0) {
    output = (
      <EmptyState title="Nobody matches these settings">
        <p>Lower the minimum ice time, or choose another team or position.</p>
      </EmptyState>
    );
  } else {
    const data = query.data;
    const team = catalog.teams.find((t) => t.code === state.team);
    const who = isTeams
      ? 'All teams.'
      : `${team ? `${team.name} ` : ''}${POSITION_PHRASE[state.position]} with at least ${minToi} minutes.`;
    const subtitles = [
      `${data.season_label} regular season, ${situationLabel(catalog, data.situation)}.`,
      who.charAt(0).toUpperCase() + who.slice(1),
    ];
    output = (
      <ChartFrame
        kind="leaderboard"
        title={`${leaderboardTitle(def, state.order)} ${data.season_label} ${data.situation}`}
        busy={query.isFetching}
        table={
          <DataTable
            caption={`${leaderboardTitle(def, state.order)}, ${data.season_label}, ${data.situation_label}`}
            columns={[
              {
                key: 'rank',
                header: 'Rank',
                numeric: true,
                cell: (r) => String(rows.indexOf(r) + 1),
              },
              {
                key: 'name',
                header: isTeams ? 'Team' : 'Player',
                rowHeader: true,
                cell: (r) => r.name,
              },
              ...(isTeams
                ? []
                : [
                    {
                      key: 'detail',
                      header: 'Team and position',
                      cell: (r: LeaderboardRow) => r.detail,
                    },
                  ]),
              {
                key: 'value',
                header: def.label,
                numeric: true,
                cell: (r) => formatValue(r.value, def),
              },
            ]}
            rows={rows}
            rowKey={(r) => r.id}
          />
        }
      >
        {(width) => (
          <LeaderboardChart
            id={chartId}
            title={leaderboardTitle(def, state.order)}
            subtitles={subtitles}
            rows={rows}
            def={def}
            sources={data.sources}
            width={width}
            theme={theme}
          />
        )}
      </ChartFrame>
    );
  }

  return (
    <StudioLayout
      title="Leaderboard"
      intro="Rank skaters or teams by any metric. Filter skaters by position and team; teams are always ranked league-wide."
      controls={controls}
    >
      {output}
    </StudioLayout>
  );
}

export function LeaderboardStudio() {
  return <CatalogGate>{(catalog) => <LeaderboardStudioBody catalog={catalog} />}</CatalogGate>;
}
