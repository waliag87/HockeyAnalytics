/** React Query hooks. Keys are derived from the full parameter object, so every distinct chart is cached separately. */
import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { getJson } from './client';
import type {
  Cards,
  Catalog,
  Entity,
  PositionFilter,
  SearchResults,
  Situation,
  SkaterTable,
  TeamTable,
} from './types';

export function useCatalog() {
  return useQuery({
    queryKey: ['catalog'],
    queryFn: ({ signal }) => getJson<Catalog>('/v1/catalog', {}, signal),
    staleTime: 5 * 60_000,
  });
}

export interface SkaterTableParams {
  season: number;
  situation: Situation;
  metrics: readonly string[];
  position?: PositionFilter;
  teams?: readonly string[];
  minToi?: number;
  sort?: string;
  order?: 'asc' | 'desc';
  limit?: number;
}

export function skaterTableQuery(p: SkaterTableParams) {
  return {
    queryKey: ['skaters', p] as const,
    queryFn: ({ signal }: { signal: AbortSignal }) =>
      getJson<SkaterTable>(
        '/v1/skaters',
        {
          season: p.season,
          situation: p.situation,
          metrics: p.metrics,
          position: p.position,
          teams: p.teams,
          min_toi: p.minToi,
          sort: p.sort,
          order: p.order,
          limit: p.limit,
        },
        signal,
      ),
  };
}

export function useSkaterTable(params: SkaterTableParams | null) {
  return useQuery({
    ...skaterTableQuery(params ?? { season: 0, situation: '5v5', metrics: [] }),
    enabled: params !== null && params.metrics.length > 0,
    placeholderData: keepPreviousData,
  });
}

export interface TeamTableParams {
  season: number;
  situation: Situation;
  metrics: readonly string[];
}

export function teamTableQuery(p: TeamTableParams) {
  return {
    queryKey: ['teams', p] as const,
    queryFn: ({ signal }: { signal: AbortSignal }) =>
      getJson<TeamTable>(
        '/v1/teams',
        { season: p.season, situation: p.situation, metrics: p.metrics },
        signal,
      ),
  };
}

export function useTeamTable(params: TeamTableParams | null) {
  return useQuery({
    ...teamTableQuery(params ?? { season: 0, situation: '5v5', metrics: [] }),
    enabled: params !== null && params.metrics.length > 0,
    placeholderData: keepPreviousData,
  });
}

export interface CardsParams {
  season: number;
  situation: Situation;
  ids: readonly number[];
  metrics: readonly string[];
  minToi: number;
}

export function useCards(params: CardsParams | null) {
  return useQuery({
    queryKey: ['cards', params],
    queryFn: ({ signal }) =>
      getJson<Cards>(
        '/v1/skaters/cards',
        {
          season: params?.season,
          situation: params?.situation,
          ids: params?.ids,
          metrics: params?.metrics,
          min_toi: params?.minToi,
        },
        signal,
      ),
    enabled: params !== null && params.ids.length > 0 && params.metrics.length > 0,
    placeholderData: keepPreviousData,
  });
}

export function usePlayerSearch(season: number, query: string) {
  const q = query.trim();
  return useQuery({
    queryKey: ['search', season, q],
    queryFn: ({ signal }) =>
      getJson<SearchResults>('/v1/skaters/search', { season, q, limit: 8 }, signal),
    enabled: q.length >= 2,
    staleTime: 60_000,
    placeholderData: keepPreviousData,
  });
}

export type { Entity };
