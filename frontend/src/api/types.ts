/** Wire types for the Iceplot API (mirrors backend/crates/iceplot-server/src/dto.rs). */

export type Situation = '5v5' | 'all' | '5v4' | '4v5';
export type Position = 'C' | 'L' | 'R' | 'D';
export type PositionFilter = 'all' | 'F' | 'D' | Position;
export type Unit = 'count' | 'per60' | 'percent' | 'minutes';
export type Polarity = 'higher_is_better' | 'lower_is_better' | 'neutral';
export type Entity = 'skaters' | 'teams';

export interface SourceAttribution {
  name: string;
  url: string;
}

export interface MetricDef {
  id: string;
  label: string;
  short_label: string;
  description: string;
  category: string;
  category_label: string;
  unit: Unit;
  polarity: Polarity;
  precision: number;
}

export interface SeasonInfo {
  id: number;
  label: string;
  generated_at: string;
  situations: Situation[];
  sources: SourceAttribution[];
  skaters: number;
  suggested_min_toi: Partial<Record<Situation, number>>;
}

export interface TeamInfo {
  code: string;
  name: string;
  conference: string | null;
  division: string | null;
}

export interface Catalog {
  updated_at: string | null;
  seasons: SeasonInfo[];
  situations: { id: Situation; label: string }[];
  metrics: { skater: MetricDef[]; team: MetricDef[]; card_default: string[] };
  teams: TeamInfo[];
}

export interface Summary {
  count: number;
  mean: number;
  median: number;
  min: number;
  max: number;
}

export interface PlayerInfo {
  id: number;
  name: string;
  team: string;
  position: Position;
}

export type MetricValues = Record<string, number | null>;

interface TableMeta {
  season: number;
  season_label: string;
  situation: Situation;
  situation_label: string;
  metrics: string[];
  population: number;
  league: Record<string, Summary | null>;
  sources: SourceAttribution[];
}

export interface SkaterRow {
  player: PlayerInfo;
  values: MetricValues;
  percentiles: MetricValues;
}

export interface SkaterTable extends TableMeta {
  min_toi: number;
  rows: SkaterRow[];
}

export interface TeamRow {
  team: TeamInfo;
  values: MetricValues;
  percentiles: MetricValues;
}

export interface TeamTable extends TableMeta {
  rows: TeamRow[];
}

export interface CardMetric {
  id: string;
  value: number | null;
  percentile: number | null;
  peer_median: number | null;
}

export interface Card {
  player: PlayerInfo;
  team_name: string;
  games_played: number;
  toi_minutes: number;
  peer_group: 'forward' | 'defense';
  peer_group_label: string;
  peers: number;
  meets_minimum: boolean;
  metrics: CardMetric[];
}

export interface Cards {
  season: number;
  season_label: string;
  situation: Situation;
  situation_label: string;
  min_toi: number;
  sources: SourceAttribution[];
  cards: Card[];
}

export interface SearchResults {
  season: number;
  results: PlayerInfo[];
}
