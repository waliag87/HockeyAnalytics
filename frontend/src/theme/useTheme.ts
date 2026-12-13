import { createContext, useContext } from 'react';
import type { ChartTheme, ThemeMode } from './chartTheme';

export interface ThemeContextValue {
  mode: ThemeMode;
  /** True when the user picked a theme rather than following the system. */
  explicit: boolean;
  setMode: (mode: ThemeMode) => void;
  chart: ChartTheme;
}

export const ThemeContext = createContext<ThemeContextValue | null>(null);

export function useTheme(): ThemeContextValue {
  const value = useContext(ThemeContext);
  if (!value) throw new Error('useTheme must be used inside <ThemeProvider>');
  return value;
}
