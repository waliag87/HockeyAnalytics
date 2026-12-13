/**
 * Starting points for the builder: each is a ready-made chart (a URL) that the user
 * then changes. The player card and comparison keep their own studios.
 */
import type { IconKind } from './ChartIcon';

export interface Template {
  id: string;
  title: string;
  description: string;
  icon: IconKind;
  /** Builder query, or a full path for the studios outside the builder. */
  to: string;
}

export interface TemplateGroup {
  label: string;
  templates: Template[];
}

const make = (query: string) => `/make?${query}`;

export const TEMPLATE_GROUPS: TemplateGroup[] = [
  {
    label: 'Players',
    templates: [
      {
        id: 'card',
        title: 'Player card',
        description: 'One skater’s percentile ranks across every part of the game.',
        icon: 'card',
        to: '/studio/card',
      },
      {
        id: 'compare',
        title: 'Compare players',
        description: 'Up to three skaters side by side, metric by metric.',
        icon: 'compare',
        to: '/studio/compare',
      },
      {
        id: 'rank',
        title: 'Where a player ranks',
        description: 'Every skater as a dot. Find anyone in the crowd.',
        icon: 'distribution',
        to: make('chart=distribution&entity=skaters&metric=points_per60'),
      },
      {
        id: 'career',
        title: 'Season by season',
        description: 'Follow up to four players across every season loaded.',
        icon: 'trend',
        to: make('chart=trend&entity=skaters&metric=points_per60'),
      },
      {
        id: 'finishing',
        title: 'Shooting vs finishing',
        description: 'Chances created against goals scored, coloured by position.',
        icon: 'scatter',
        to: make('chart=scatter&entity=skaters&x=ixg_per60&y=goals_per60&color=position&fit=1'),
      },
    ],
  },
  {
    label: 'Teams',
    templates: [
      {
        id: 'control',
        title: 'Who controls play',
        description: 'Expected goals for and against at 5-on-5.',
        icon: 'scatter',
        to: make('chart=scatter&entity=teams&x=xgf_per60&y=xga_per60'),
      },
      {
        id: 'luck',
        title: 'Luck check',
        description: 'PDO against expected-goal share: who is riding the bounces.',
        icon: 'scatter',
        to: make('chart=scatter&entity=teams&x=xgf_pct&y=pdo'),
      },
      {
        id: 'team-grid',
        title: 'Team grid',
        description: 'Every team’s percentile in eight key numbers.',
        icon: 'heatmap',
        to: make('chart=heatmap&entity=teams&n=40'),
      },
      {
        id: 'team-trend',
        title: 'Team trend',
        description: 'A team’s expected-goal share season by season.',
        icon: 'trend',
        to: make('chart=trend&entity=teams&metric=xgf_pct'),
      },
    ],
  },
  {
    label: 'League',
    templates: [
      {
        id: 'leaders',
        title: 'Leaderboard',
        description: 'The top 20 in any metric, or the bottom 20.',
        icon: 'bar',
        to: make('chart=bar&entity=skaters&metric=points_per60'),
      },
      {
        id: 'goalies',
        title: 'Goaltending ranking',
        description: 'Team goals saved above expected.',
        icon: 'bar',
        to: make('chart=bar&entity=teams&metric=gsax'),
      },
      {
        id: 'skater-grid',
        title: 'Skater grid',
        description: 'The top skaters’ percentiles across eight metrics.',
        icon: 'heatmap',
        to: make('chart=heatmap&entity=skaters'),
      },
      {
        id: 'blank',
        title: 'Start from scratch',
        description: 'A scatter plot with the default metrics. Change anything.',
        icon: 'scatter',
        to: make('chart=scatter'),
      },
    ],
  },
];
