import { useId, useMemo, useState } from 'react';
import { useSkaterTable, useTeamTable } from '../../api/queries';
import type { Catalog, Entity } from '../../api/types';
import { ScatterChart, type ScatterPoint } from '../../charts/ScatterChart';
import { ChartFrame } from '../../components/chart/ChartFrame';
import { DataTable } from '../../components/chart/DataTable';
import { SegmentedField, SelectField } from '../../components/controls/fields';
import { PlayerCombobox } from '../../components/controls/PlayerCombobox';
import { EmptyState, ErrorState, Loading } from '../../components/status/Status';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import { effectiveMinToi, metricsFor, readScatter, writeScatter } from '../../lib/chartState';
import { formatPercentile, formatValue } from '../../lib/format';
import { useTheme } from '../../theme/useTheme';
import { POSITION_OPTIONS, POSITION_PHRASE, metricGroups, situationLabel } from './options';
import { scatterPoints, scatterTitle } from './scatterData';
import { BaseControls, CatalogGate, ChipList, StudioLayout } from './shared';
import styles from './Studio.module.css';
import { useUrlState } from './useUrlState';

const MAX_HIGHLIGHTS = 12;

function ScatterStudioBody({ catalog }: { catalog: Catalog }) {
  const [state, update] = useUrlState(catalog, readScatter, writeScatter);
  const { chart: theme } = useTheme();
  const chartId = useId();
  const [teamToAdd, setTeamToAdd] = useState('');
  const minToi = effectiveMinToi(state, catalog);
  const defs = metricsFor(catalog, state.entity);
  const xDef = defs.find((d) => d.id === state.x);
  const yDef = defs.find((d) => d.id === state.y);
  const metrics = [...new Set([state.x, state.y])];
  const isTeams = state.entity === 'teams';

  const teamQuery = useTeamTable(
    isTeams ? { season: state.season, situation: state.situation, metrics } : null,
  );
  const skaterQuery = useSkaterTable(
    isTeams
      ? null
      : {
          season: state.season,
          situation: state.situation,
          metrics,
          position: state.position,
          minToi,
          sort: state.x,
          limit: 2000,
        },
  );
  const query = isTeams ? teamQuery : skaterQuery;
  const points = useMemo(
    () => scatterPoints(state.entity, query.data, state.x, state.y),
    [state.entity, query.data, state.x, state.y],
  );
  const names = new Map(points.map((p) => [p.id, p.name]));
  const highlight = new Set(state.highlight);
  useDocumentTitle(xDef && yDef ? scatterTitle(xDef, yDef) : 'Scatter plot');

  const toggle = (id: string) =>
    update({
      highlight: highlight.has(id)
        ? state.highlight.filter((h) => h !== id)
        : [...state.highlight, id].slice(-MAX_HIGHLIGHTS),
    });

  const controls = (
    <>
      <SegmentedField<Entity>
        legend="Plot"
        value={state.entity}
        // Metric ids and highlights differ between teams and skaters, so start fresh.
        onChange={(entity) => update({ entity, x: '', y: '', highlight: [] })}
        options={[
          { value: 'teams', label: 'Teams' },
          { value: 'skaters', label: 'Skaters' },
        ]}
      />
      <SelectField
        label="Across (x axis)"
        value={state.x}
        onChange={(x) => update({ x })}
        groups={metricGroups(defs)}
      />
      <SelectField
        label="Up (y axis)"
        value={state.y}
        onChange={(y) => update({ y })}
        groups={metricGroups(defs)}
      />
      <BaseControls catalog={catalog} state={state} onChange={update} showMinToi={!isTeams} />
      {!isTeams && (
        <SelectField
          label="Positions"
          value={state.position}
          onChange={(position) => update({ position })}
          options={POSITION_OPTIONS}
        />
      )}
      {isTeams ? (
        <div className={styles.row}>
          <SelectField
            label="Highlight a team"
            value={teamToAdd}
            onChange={setTeamToAdd}
            options={[
              { value: '', label: 'Choose a team' },
              ...catalog.teams
                .filter((t) => !highlight.has(t.code))
                .map((t) => ({ value: t.code, label: t.name })),
            ]}
          />
          <button
            type="button"
            className={styles.secondary}
            disabled={teamToAdd === ''}
            onClick={() => {
              toggle(teamToAdd);
              setTeamToAdd('');
            }}
          >
            Highlight
          </button>
        </div>
      ) : (
        <PlayerCombobox
          label="Highlight a player"
          season={state.season}
          exclude={state.highlight.map(Number)}
          onSelect={(player) => toggle(String(player.id))}
          hint="You can also select a point on the chart."
        />
      )}
      <ChipList
        label="Highlighted"
        items={state.highlight.map((id) => ({
          id,
          label: names.get(id) ?? catalog.teams.find((t) => t.code === id)?.name ?? `Player ${id}`,
        }))}
        onRemove={toggle}
      />
    </>
  );

  let output;
  if (!xDef || !yDef) {
    output = <Loading />;
  } else if (query.isError) {
    output = <ErrorState error={query.error} onRetry={() => void query.refetch()} />;
  } else if (!query.data) {
    output = <Loading />;
  } else if (points.length === 0) {
    output = (
      <EmptyState title="No points match these settings">
        <p>Lower the minimum ice time or choose more positions.</p>
      </EmptyState>
    );
  } else {
    const data = query.data;
    const subtitles = [
      `${data.season_label} regular season, ${situationLabel(catalog, data.situation)}.`,
      isTeams
        ? `All ${points.length} teams. Dashed lines mark league medians.`
        : `${points.length} ${POSITION_PHRASE[state.position]} with at least ${minToi} minutes. Dashed lines mark medians.`,
    ];
    output = (
      <ChartFrame
        kind="scatter"
        title={`${scatterTitle(xDef, yDef)} ${data.season_label} ${data.situation}`}
        busy={query.isFetching}
        table={
          <DataTable
            caption={`${scatterTitle(xDef, yDef)}, ${data.season_label}, ${data.situation_label}`}
            columns={[
              {
                key: 'name',
                header: isTeams ? 'Team' : 'Player',
                rowHeader: true,
                cell: (p) => p.name,
              },
              ...(isTeams
                ? []
                : [
                    {
                      key: 'detail',
                      header: 'Team and position',
                      cell: (p: ScatterPoint) => p.detail,
                    },
                  ]),
              {
                key: 'x',
                header: xDef.short_label,
                title: xDef.label,
                numeric: true,
                cell: (p) => formatValue(p.x, xDef),
              },
              {
                key: 'xp',
                header: `${xDef.short_label} percentile`,
                numeric: true,
                cell: (p) => formatPercentile(p.xPct),
              },
              {
                key: 'y',
                header: yDef.short_label,
                title: yDef.label,
                numeric: true,
                cell: (p) => formatValue(p.y, yDef),
              },
              {
                key: 'yp',
                header: `${yDef.short_label} percentile`,
                numeric: true,
                cell: (p) => formatPercentile(p.yPct),
              },
            ]}
            rows={points}
            rowKey={(p) => p.id}
          />
        }
      >
        {(width) => (
          <ScatterChart
            id={chartId}
            title={scatterTitle(xDef, yDef)}
            subtitles={subtitles}
            points={points}
            xDef={xDef}
            yDef={yDef}
            xMedian={data.league[state.x]?.median ?? null}
            yMedian={data.league[state.y]?.median ?? null}
            highlight={highlight}
            labelAll={isTeams}
            sources={data.sources}
            width={width}
            theme={theme}
            onToggleHighlight={toggle}
          />
        )}
      </ChartFrame>
    );
  }

  return (
    <StudioLayout
      title="Scatter plot"
      intro="Any two metrics against each other, for teams or skaters. Axes flip where lower is better, so up and to the right is always good."
      controls={controls}
    >
      {output}
    </StudioLayout>
  );
}

export function ScatterStudio() {
  return <CatalogGate>{(catalog) => <ScatterStudioBody catalog={catalog} />}</CatalogGate>;
}
