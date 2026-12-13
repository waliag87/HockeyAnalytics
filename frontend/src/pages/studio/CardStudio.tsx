import { useEffect, useId, useMemo } from 'react';
import { useCards, useSkaterTable } from '../../api/queries';
import type { Catalog } from '../../api/types';
import { PercentileCard } from '../../charts/PercentileCard';
import { ChartFrame } from '../../components/chart/ChartFrame';
import { DataTable } from '../../components/chart/DataTable';
import { MetricChecklist } from '../../components/controls/MetricChecklist';
import { PlayerCombobox } from '../../components/controls/PlayerCombobox';
import { EmptyState, ErrorState, Loading } from '../../components/status/Status';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import { MAX_CARD_METRICS, effectiveMinToi, readCard, writeCard } from '../../lib/chartState';
import { formatPercentile, formatValue } from '../../lib/format';
import { useTheme } from '../../theme/useTheme';
import { BaseControls, CatalogGate, StudioLayout } from './shared';
import { metricMap } from './options';
import { useUrlState } from './useUrlState';

function CardStudioBody({ catalog }: { catalog: Catalog }) {
  const [state, update] = useUrlState(catalog, readCard, writeCard);
  const { chart: theme } = useTheme();
  const chartId = useId();
  const minToi = effectiveMinToi(state, catalog);
  const defs = useMemo(() => metricMap(catalog.metrics.skater), [catalog]);

  // With no player chosen, open on the season's points leader.
  const leader = useSkaterTable(
    state.player === null
      ? {
          season: state.season,
          situation: state.situation,
          metrics: ['points'],
          sort: 'points',
          order: 'desc',
          limit: 1,
          minToi,
        }
      : null,
  );
  const leaderId = leader.data?.rows[0]?.player.id;
  useEffect(() => {
    if (state.player === null && leaderId !== undefined) update({ player: leaderId });
  }, [state.player, leaderId, update]);

  const cards = useCards(
    state.player === null
      ? null
      : {
          season: state.season,
          situation: state.situation,
          ids: [state.player],
          metrics: state.metrics,
          minToi,
        },
  );
  const card = cards.data?.cards[0];
  useDocumentTitle(card ? `${card.player.name} percentile card` : 'Player card');

  const controls = (
    <>
      <PlayerCombobox
        label="Player"
        season={state.season}
        onSelect={(player) => update({ player: player.id })}
        hint={
          card
            ? `Showing ${card.player.name}. Type at least two letters to search.`
            : 'Type at least two letters to search.'
        }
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
        <p>Tick metrics under Settings to build the card.</p>
      </EmptyState>
    );
  } else if (cards.isError) {
    output = <ErrorState error={cards.error} onRetry={() => void cards.refetch()} />;
  } else if (leader.isError) {
    output = <ErrorState error={leader.error} onRetry={() => void leader.refetch()} />;
  } else if (!card || !cards.data) {
    output = <Loading />;
  } else {
    const data = cards.data;
    output = (
      <ChartFrame
        kind="card"
        title={`${card.player.name} ${data.season_label} ${data.situation}`}
        busy={cards.isFetching}
        table={
          <DataTable
            caption={`${card.player.name}, ${data.season_label}, ${data.situation_label}`}
            columns={[
              { key: 'metric', header: 'Metric', rowHeader: true, cell: (m) => m.def.label },
              {
                key: 'value',
                header: 'Value',
                numeric: true,
                cell: (m) => formatValue(m.value, m.def),
              },
              {
                key: 'pct',
                header: 'Percentile',
                numeric: true,
                cell: (m) => formatPercentile(m.percentile),
              },
              {
                key: 'median',
                header: `Median ${card.peer_group === 'defense' ? 'defender' : 'forward'}`,
                numeric: true,
                cell: (m) => formatValue(m.peer_median, m.def),
              },
            ]}
            rows={card.metrics.flatMap((m) => {
              const def = defs.get(m.id);
              return def ? [{ ...m, def }] : [];
            })}
            rowKey={(m) => m.id}
          />
        }
      >
        {(width) => (
          <PercentileCard
            id={chartId}
            card={card}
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
      title="Player card"
      intro="Where one skater ranks among every forward or defender who cleared the ice-time minimum. Red bars sit near the top of the league, blue near the bottom."
      controls={controls}
    >
      {output}
    </StudioLayout>
  );
}

export function CardStudio() {
  return <CatalogGate>{(catalog) => <CardStudioBody catalog={catalog} />}</CatalogGate>;
}
