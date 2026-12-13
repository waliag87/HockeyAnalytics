/** Accounts and saved charts: types, requests and React Query hooks. */
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import { ApiError, getJson, sendJson } from './client';

export interface User {
  username: string;
  createdAt: string;
}

export type ChartKind = 'card' | 'compare' | 'scatter' | 'leaderboard' | 'builder';

export interface SavedChart {
  id: number;
  kind: ChartKind;
  title: string;
  /** The studio URL's query string, without the leading `?`. */
  query: string;
  createdAt: string;
  updatedAt: string;
}

export interface NewChart {
  kind: ChartKind;
  title: string;
  query: string;
}

export interface Credentials {
  username: string;
  password: string;
}

export const sessionKey = ['session'] as const;
export const chartsKey = ['charts'] as const;

/** Where a saved chart opens. */
export function chartPath(chart: Pick<SavedChart, 'kind' | 'query'>): string {
  const base = chart.kind === 'builder' ? '/make' : `/studio/${chart.kind}`;
  return `${base}${chart.query ? `?${chart.query}` : ''}`;
}

/**
 * A `next` parameter is only followed when it is a path on this site, so a crafted
 * sign-in link can never send someone elsewhere afterwards.
 */
export function safeNext(raw: string | null, fallback = '/my-charts'): string {
  if (!raw?.startsWith('/') || raw.startsWith('//') || raw.startsWith('/\\')) return fallback;
  return raw;
}

const isUnauthorized = (error: unknown) => error instanceof ApiError && error.status === 401;

/** The signed-in account, or `null` when signed out. */
export function useSession() {
  return useQuery({
    queryKey: sessionKey,
    queryFn: async ({ signal }) => {
      try {
        return await getJson<User>('/v1/auth/me', {}, signal);
      } catch (error) {
        if (isUnauthorized(error)) return null;
        throw error;
      }
    },
    staleTime: 5 * 60_000,
  });
}

function signedIn(client: QueryClient, user: User) {
  client.setQueryData(sessionKey, user);
  client.removeQueries({ queryKey: chartsKey });
}

function signedOut(client: QueryClient) {
  client.setQueryData(sessionKey, null);
  client.removeQueries({ queryKey: chartsKey });
}

/** A session that ended elsewhere (expired, or signed out on another device). */
function onAccountError(client: QueryClient) {
  return (error: unknown) => {
    if (isUnauthorized(error)) signedOut(client);
  };
}

export function useSignIn() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (credentials: Credentials) => sendJson<User>('POST', '/v1/auth/login', credentials),
    onSuccess: (user) => signedIn(client, user),
  });
}

export function useCreateAccount() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (credentials: Credentials) =>
      sendJson<User>('POST', '/v1/auth/register', credentials),
    onSuccess: (user) => signedIn(client, user),
  });
}

export function useSignOut() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => sendJson('POST', '/v1/auth/logout'),
    onSuccess: () => signedOut(client),
  });
}

export function useChangePassword() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (change: { currentPassword: string; newPassword: string }) =>
      sendJson('PUT', '/v1/auth/password', change),
    onError: onAccountError(client),
  });
}

export function useDeleteAccount() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (password: string) => sendJson('DELETE', '/v1/auth/me', { password }),
    onSuccess: () => signedOut(client),
    onError: onAccountError(client),
  });
}

export function useSavedCharts(enabled: boolean) {
  const client = useQueryClient();
  return useQuery({
    queryKey: chartsKey,
    queryFn: async ({ signal }) => {
      try {
        return (await getJson<{ charts: SavedChart[] }>('/v1/charts', {}, signal)).charts;
      } catch (error) {
        onAccountError(client)(error);
        throw error;
      }
    },
    enabled,
    staleTime: 0,
  });
}

export function useSaveChart() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (chart: NewChart) => sendJson<SavedChart>('POST', '/v1/charts', chart),
    onSuccess: () => client.invalidateQueries({ queryKey: chartsKey }),
    onError: onAccountError(client),
  });
}

export function useRenameChart() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, title }: { id: number; title: string }) =>
      sendJson<SavedChart>('PATCH', `/v1/charts/${id}`, { title }),
    onSuccess: (chart) =>
      client.setQueryData<SavedChart[]>(chartsKey, (charts) =>
        charts?.map((c) => (c.id === chart.id ? chart : c)),
      ),
    onError: onAccountError(client),
  });
}

export function useDeleteChart() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => sendJson('DELETE', `/v1/charts/${id}`),
    onSuccess: (_, id) =>
      client.setQueryData<SavedChart[]>(chartsKey, (charts) => charts?.filter((c) => c.id !== id)),
    onError: onAccountError(client),
  });
}
