import { useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import { chartTheme, type ThemeMode } from './chartTheme';
import { ThemeContext } from './useTheme';

const STORAGE_KEY = 'iceplot-theme';

function systemMode(): ThemeMode {
  return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function savedMode(): ThemeMode | null {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    return saved === 'light' || saved === 'dark' ? saved : null;
  } catch {
    return null;
  }
}

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [explicitMode, setExplicitMode] = useState<ThemeMode | null>(savedMode);
  const [system, setSystem] = useState<ThemeMode>(systemMode);

  useEffect(() => {
    const query = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = () => setSystem(query.matches ? 'dark' : 'light');
    query.addEventListener('change', onChange);
    return () => query.removeEventListener('change', onChange);
  }, []);

  const mode = explicitMode ?? system;

  useEffect(() => {
    const root = document.documentElement;
    if (explicitMode) root.dataset.theme = explicitMode;
    else delete root.dataset.theme;
  }, [explicitMode]);

  const setMode = useCallback((next: ThemeMode) => {
    setExplicitMode(next);
    try {
      localStorage.setItem(STORAGE_KEY, next);
    } catch {
      /* Storage unavailable: the choice lasts for this visit only. */
    }
  }, []);

  const value = useMemo(
    () => ({ mode, explicit: explicitMode !== null, setMode, chart: chartTheme(mode) }),
    [mode, explicitMode, setMode],
  );
  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
}
