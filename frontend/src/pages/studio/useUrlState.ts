import { useCallback, useEffect, useMemo } from 'react';
import { useLocation, useNavigate } from 'react-router';
import type { Catalog } from '../../api/types';

/** URLSearchParams escapes commas; lists read better (and copy better) without that. */
function prettySearch(params: URLSearchParams): string {
  const text = params.toString().replaceAll('%2C', ',');
  return text ? `?${text}` : '';
}

/**
 * Chart state backed by the URL. The URL is rewritten in canonical form (season
 * pinned, invalid values dropped), and updates replace the history entry so the Back
 * button leaves the studio rather than stepping through every tweak.
 */
export function useUrlState<S>(
  catalog: Catalog,
  read: (params: URLSearchParams, catalog: Catalog) => S,
  write: (state: S) => URLSearchParams,
): [S, (patch: Partial<S>) => void] {
  const location = useLocation();
  const navigate = useNavigate();
  const state = useMemo(
    () => read(new URLSearchParams(location.search), catalog),
    [location.search, catalog, read],
  );
  const canonical = prettySearch(write(state));

  useEffect(() => {
    if (canonical !== location.search) void navigate({ search: canonical }, { replace: true });
  }, [canonical, location.search, navigate]);

  const update = useCallback(
    (patch: Partial<S>) =>
      void navigate({ search: prettySearch(write({ ...state, ...patch })) }, { replace: true }),
    [navigate, state, write],
  );

  return [state, update];
}
