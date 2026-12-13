/**
 * Turns API tables into the rows every builder chart draws from. Values and
 * percentiles are resolved per metric slot, formulas included: their percentiles are
 * computed here against the same population the server ranks against.
 */
import { keepPreviousData, useQueries, useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';
import { skaterTableQuery, teamTableQuery } from '../api/queries';
import type { Catalog, Position, SkaterTable, SourceAttribution, TeamTable } from '../api/types';
import { effectiveMinToi, seasonInfo } from '../lib/chartState';
import { surname } from '../lib/names';
import { median, percentileOf, type ResolvedMetric } from './formula';
import { operandsOf, type BuilderSpec } from './spec';

export interface Entry {
  /** Player id or team code. */
  id: string;
  /** Short on-chart label: surname or team code. */
  label: string;
  name: string;
  detail: string;
  team: string;
  position: Position | null;
  values: Record<string, number | null>;
  percentiles: Record<string, number | null>;
}

export interface Frame {
  season: number;
  seasonLabel: string;
  situationLabel: string;
  sources: SourceAttribution[];
  minToi: number | null;
  /** Everyone ranked, before team filters. */
  population: Entry[];
  /** What the chart shows: the population narrowed by the team filter. */
  entries: Entry[];
  medians: Record<string, number | null>;
}

type Table = SkaterTable | TeamTable;

function baseEntries(table: Table): (Omit<Entry, 'values' | 'percentiles'> & {
  raw: Record<string, number | null>;
  rawPct: Record<string, number | null>;
})[] {
  if ('min_toi' in table) {
    return table.rows.map((r) => ({
      id: String(r.player.id),
      label: surname(r.player.name),
      name: r.player.name,
      detail: `${r.player.team}, ${r.player.position}`,
      team: r.player.team,
      position: r.player.position,
      raw: r.values,
      rawPct: r.percentiles,
    }));
  }
  return table.rows.map((r) => ({
    id: r.team.code,
    label: r.team.code,
    name: r.team.name,
    detail: r.team.division ? `${r.team.division} Division` : r.team.code,
    team: r.team.code,
    position: null,
    raw: r.values,
    rawPct: r.percentiles,
  }));
}

export function buildFrame(
  table: Table,
  slots: readonly ResolvedMetric[],
  teamFilter: readonly string[],
): Frame {
  const base = baseEntries(table);
  const population: Entry[] = base.map((b) => ({
    id: b.id,
    label: b.label,
    name: b.name,
    detail: b.detail,
    team: b.team,
    position: b.position,
    values: Object.fromEntries(slots.map((s) => [s.id, s.compute(b.raw)])),
    percentiles: {},
  }));
  const medians: Record<string, number | null> = {};
  for (const slot of slots) {
    const sorted = population
      .map((e) => e.values[slot.id])
      .filter((v): v is number => v !== null && v !== undefined && Number.isFinite(v))
      .sort((a, b) => a - b);
    medians[slot.id] = median(sorted);
    population.forEach((entry, i) => {
      const value = entry.values[slot.id] ?? null;
      // Catalog metrics use the server's percentile; formulas are ranked here.
      entry.percentiles[slot.id] = slot.formula
        ? value === null
          ? null
          : percentileOf(value, sorted, slot.def.polarity)
        : (base[i]?.rawPct[slot.id] ?? null);
    });
  }
  return {
    season: table.season,
    seasonLabel: table.season_label,
    situationLabel: table.situation_label,
    sources: table.sources,
    minToi: 'min_toi' in table ? table.min_toi : null,
    population,
    entries:
      teamFilter.length > 0 ? population.filter((e) => teamFilter.includes(e.team)) : population,
    medians,
  };
}

function tableQuery(spec: BuilderSpec, catalog: Catalog, season: number, metrics: string[]) {
  return spec.entity === 'teams'
    ? teamTableQuery({ season, situation: spec.situation, metrics })
    : skaterTableQuery({
        season,
        situation: spec.situation,
        metrics,
        position: spec.position,
        minToi: effectiveMinToi({ ...spec, season }, catalog),
      });
}

/** The current season's frame, for every chart except trends. */
export function useFrame(spec: BuilderSpec, catalog: Catalog, slots: readonly ResolvedMetric[]) {
  const metrics = operandsOf(slots);
  const query = useQuery({
    ...(tableQuery(spec, catalog, spec.season, metrics) as ReturnType<typeof teamTableQuery>),
    enabled: metrics.length > 0 && spec.chart !== 'trend',
    placeholderData: keepPreviousData,
  });
  const frame = useMemo(
    () => (query.data ? buildFrame(query.data as Table, slots, spec.teams) : undefined),
    [query.data, slots, spec.teams],
  );
  return { ...query, frame };
}

/** Seasons a trend covers, oldest first, in the situation chosen. */
export function trendSeasons(spec: BuilderSpec, catalog: Catalog): number[] {
  return catalog.seasons
    .filter((s) => s.situations.includes(spec.situation))
    .map((s) => s.id)
    .sort((a, b) => a - b);
}

/** One frame per season, for trend charts. */
export function useTrendFrames(
  spec: BuilderSpec,
  catalog: Catalog,
  slots: readonly ResolvedMetric[],
) {
  const metrics = operandsOf(slots);
  const seasons = spec.chart === 'trend' ? trendSeasons(spec, catalog) : [];
  return useQueries({
    queries: seasons.map((season) => ({
      ...(tableQuery({ ...spec, minToi: spec.minToi }, catalog, season, metrics) as ReturnType<
        typeof teamTableQuery
      >),
      enabled: metrics.length > 0 && seasonInfo(catalog, season) !== undefined,
      staleTime: 5 * 60_000,
    })),
    combine: (results) => ({
      isPending: results.some((r) => r.isPending),
      isFetching: results.some((r) => r.isFetching),
      error: results.find((r) => r.error)?.error ?? null,
      refetch: () => results.forEach((r) => void r.refetch()),
      frames: results
        .map((r) => (r.data ? buildFrame(r.data as Table, slots, []) : null))
        .filter((f): f is Frame => f !== null),
    }),
  });
}
