/** Display formatting for metric values. All numbers are rendered via Intl for locale-aware separators. */
import type { MetricDef } from '../api/types';

const SIGNED = new Set([
  'rel_cf_pct',
  'rel_xgf_pct',
  'goals_above_expected',
  'goals_above_expected_per60',
  'gsax',
  'penalty_diff_per60',
]);

/** Negative numbers take a true minus sign (U+2212), the width of the plus sign. */
function number(value: number, decimals: number, signed = false): string {
  return new Intl.NumberFormat('en-CA', {
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
    signDisplay: signed ? 'exceptZero' : 'auto',
  })
    .format(value)
    .replace('-', '\u2212');
}

/** Minutes as `m:ss`, the way hockey reports average ice time. */
export function formatClock(minutes: number): string {
  const totalSeconds = Math.round(minutes * 60);
  const m = Math.floor(totalSeconds / 60);
  const s = totalSeconds % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}

export function formatValue(value: number | null | undefined, metric: MetricDef): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '–';
  const signed = SIGNED.has(metric.id);
  switch (metric.unit) {
    case 'percent':
      return `${number(value, metric.precision, signed)}%`;
    case 'minutes':
      return metric.precision > 0 ? formatClock(value) : number(value, 0);
    case 'count':
    case 'per60':
      return number(value, metric.precision, signed);
  }
}

/** Spoken-friendly unit suffix for screen-reader summaries and tables. */
export function unitLabel(metric: MetricDef): string {
  switch (metric.unit) {
    case 'per60':
      return 'per 60 minutes';
    case 'minutes':
      return metric.precision > 0 ? 'minutes per game' : 'minutes';
    case 'percent':
    case 'count':
      return '';
  }
}

export function ordinal(n: number): string {
  const rounded = Math.round(n);
  const mod100 = rounded % 100;
  const suffix =
    mod100 >= 11 && mod100 <= 13 ? 'th' : (['th', 'st', 'nd', 'rd'][rounded % 10] ?? 'th');
  return `${rounded}${suffix}`;
}

/** Percentiles are shown as whole numbers from 0 to 100. */
export function formatPercentile(p: number | null | undefined): string {
  return p === null || p === undefined ? '–' : String(Math.round(p));
}

/**
 * Lower-cases a label's first letter so it can sit mid-sentence, leaving acronyms
 * alone: "Expected goals" → "expected goals", but "PDO" stays "PDO".
 */
export function midSentence(label: string): string {
  return /^[A-Z][a-z]/.test(label) ? label.charAt(0).toLowerCase() + label.slice(1) : label;
}
