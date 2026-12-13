/**
 * Words for builder charts: short automatic titles (the user can replace them), the
 * subtitle lines that say what is plotted, and the mapping that sends links to the
 * retired scatter and leaderboard studios into the builder.
 */
import type { Catalog, PositionFilter } from '../api/types';
import { midSentence } from '../lib/format';
import type { ResolvedMetric } from './formula';
import type { BuilderSpec } from './spec';

const ENTITY_NOUN: Record<PositionFilter, string> = {
  all: 'skaters',
  F: 'forwards',
  D: 'defenders',
  C: 'centres',
  L: 'left wingers',
  R: 'right wingers',
};

export function entityNoun(spec: Pick<BuilderSpec, 'entity' | 'position'>): string {
  return spec.entity === 'teams' ? 'teams' : ENTITY_NOUN[spec.position];
}

/** "A, B and C". */
export function listNames(names: readonly string[]): string {
  if (names.length <= 1) return names[0] ?? '';
  return `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`;
}

/** A short default title; the full metric names go in the subtitle. */
export function autoTitle(
  spec: BuilderSpec,
  slots: readonly ResolvedMetric[],
  pickNames: readonly string[],
): string {
  const [first, second] = slots;
  if (!first) return 'Chart';
  const noun = entityNoun(spec);
  switch (spec.chart) {
    case 'scatter':
      return second ? `${first.def.short_label} vs ${second.def.short_label}` : first.def.label;
    case 'bar':
      return spec.order === 'asc'
        ? `Lowest ${midSentence(first.def.label)}`
        : `${first.def.label} leaders`;
    case 'distribution':
      return `${first.def.label} across all ${noun}`;
    case 'trend':
      return pickNames.length > 0 && pickNames.length <= 2
        ? `${listNames(pickNames)}: ${midSentence(first.def.label)} by season`
        : `${first.def.label} by season`;
    case 'heatmap':
      return pickNames.length > 0 && pickNames.length <= 3
        ? `${listNames(pickNames)} at a glance`
        : `Top ${spec.count} ${noun} at a glance`;
  }
}

/** What the chart plots, in a sentence: the default subtitle. */
export function autoDescription(
  spec: BuilderSpec,
  slots: readonly ResolvedMetric[],
  shown: number,
  minToi: number | null,
  leaders: boolean,
): string {
  const noun = entityNoun(spec);
  const who =
    spec.entity === 'teams'
      ? `${shown} teams`
      : `${shown} ${noun}${minToi ? ` with ${minToi}+ minutes` : ''}`;
  const pct = spec.scale === 'percentile' ? ' percentile' : '';
  const [first, second] = slots;
  const label = (id: string | null) => slots.find((s) => s.id === id)?.def.label ?? '';
  switch (spec.chart) {
    case 'scatter': {
      const extras = [
        spec.size ? `Size shows ${midSentence(label(spec.size))}.` : '',
        spec.colorBy === 'position' ? 'Colour shows position.' : '',
        spec.colorBy === 'metric'
          ? `Colour shows ${midSentence(label(spec.color))} percentile.`
          : '',
      ].filter(Boolean);
      return [
        `${first?.def.label} across, ${midSentence(second?.def.label ?? '')} up; ${who}.`,
        ...extras,
      ].join(' ');
    }
    case 'bar':
      return `${first?.def.label}${pct}, ${spec.order === 'asc' ? 'lowest' : 'highest'} first, among ${who}.`;
    case 'distribution':
      return `Each dot is one of ${who}. Dashed lines mark the median.`;
    case 'trend':
      return leaders
        ? `${first?.def.label}${pct} each season for the latest season's top three. Dashed line: the median.`
        : `${first?.def.label}${pct} each season. Dashed line: the median.`;
    case 'heatmap':
      return `Cells are coloured by percentile among ${who}${spec.scale === 'percentile' ? '' : ' and show the value'}.`;
  }
}

/** The season and game-state line under every chart. */
export function seasonLine(
  catalog: Catalog,
  spec: BuilderSpec,
  seasons: readonly string[],
): string {
  const situation =
    catalog.situations.find((s) => s.id === spec.situation)?.label ?? spec.situation;
  if (spec.chart === 'trend' && seasons.length > 1)
    return `${seasons[0]} to ${seasons.at(-1)} regular seasons, ${situation}.`;
  return `${seasons[0] ?? ''} regular season, ${situation}.`;
}

/** Maps a retired studio link (scatter or leaderboard) to the builder. */
export function legacyBuilderSearch(studio: 'scatter' | 'leaderboard', search: string): string {
  const old = new URLSearchParams(search);
  const next = new URLSearchParams();
  next.set('chart', studio === 'scatter' ? 'scatter' : 'bar');
  for (const key of ['entity', 'season', 'sit', 'min', 'pos']) {
    const value = old.get(key);
    if (value !== null) next.set(key, value);
  }
  if (studio === 'scatter') {
    for (const key of ['x', 'y']) {
      const value = old.get(key);
      if (value !== null) next.set(key, value);
    }
    const highlight = old.get('hl');
    if (highlight) next.set('picks', highlight);
  } else {
    for (const key of ['metric', 'n', 'order']) {
      const value = old.get(key);
      if (value !== null) next.set(key, value);
    }
    const team = old.get('team');
    if (team) next.set('teams', team);
  }
  return `?${next.toString().replaceAll('%2C', ',')}`;
}
