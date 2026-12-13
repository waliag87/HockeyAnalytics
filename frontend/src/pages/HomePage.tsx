import { useId, useMemo } from 'react';
import { Link } from 'react-router';
import { useTeamTable } from '../api/queries';
import type { Catalog } from '../api/types';
import { ScatterChart } from '../charts/ScatterChart';
import { Loading } from '../components/status/Status';
import { useDocumentTitle } from '../hooks/useDocumentTitle';
import { useElementWidth } from '../hooks/useElementWidth';
import { useTheme } from '../theme/useTheme';
import styles from './HomePage.module.css';
import { CatalogGate } from './studio/shared';
import { scatterPoints, scatterTitle } from './studio/scatterData';

const HERO_X = 'xgf_per60';
const HERO_Y = 'xga_per60';

function HeroChart({ catalog }: { catalog: Catalog }) {
  const season = catalog.seasons[0];
  const { chart: theme } = useTheme();
  const id = useId();
  const [ref, width] = useElementWidth<HTMLDivElement>(560);
  const xDef = catalog.metrics.team.find((d) => d.id === HERO_X);
  const yDef = catalog.metrics.team.find((d) => d.id === HERO_Y);
  const query = useTeamTable(
    season && xDef && yDef
      ? { season: season.id, situation: '5v5', metrics: [HERO_X, HERO_Y] }
      : null,
  );
  const points = useMemo(() => scatterPoints('teams', query.data, HERO_X, HERO_Y), [query.data]);
  if (!season || !xDef || !yDef) return null;
  const link = `/studio/scatter?entity=teams&season=${season.id}&sit=5v5&x=${HERO_X}&y=${HERO_Y}`;
  return (
    <figure className={styles.heroFigure}>
      <div ref={ref} className={styles.heroCanvas}>
        {query.data && points.length > 0 ? (
          <ScatterChart
            id={id}
            title={scatterTitle(xDef, yDef)}
            subtitles={[
              `Every team, ${season.label} regular season, 5-on-5. Up and right is better.`,
            ]}
            points={points}
            xDef={xDef}
            yDef={yDef}
            xMedian={query.data.league[HERO_X]?.median ?? null}
            yMedian={query.data.league[HERO_Y]?.median ?? null}
            highlight={new Set()}
            labelAll
            sources={query.data.sources}
            width={width}
            theme={theme}
          />
        ) : (
          <Loading label="Loading this season's teams…" />
        )}
      </div>
      <figcaption className={styles.heroCaption}>
        Live from this season’s data. <Link to={link}>Open this chart in the studio</Link> to change
        the metrics or highlight teams.
      </figcaption>
    </figure>
  );
}

function Pictogram({ kind }: { kind: 'card' | 'compare' | 'scatter' | 'leaderboard' }) {
  const red = 'var(--redline)';
  const blue = 'var(--blueline)';
  const ink = 'var(--line-strong)';
  return (
    <svg className={styles.pictogram} viewBox="0 0 96 56" aria-hidden="true" focusable="false">
      {kind === 'card' &&
        [86, 64, 30, 74, 18].map((w, i) => (
          <rect
            key={i}
            x={4}
            y={4 + i * 10}
            width={w}
            height={6}
            rx={3}
            fill={w > 50 ? red : blue}
          />
        ))}
      {kind === 'compare' &&
        (
          [
            [70, 30],
            [40, 62],
            [84, 50],
            [22, 56],
          ] as const
        ).map(([a, b], i) => (
          <g key={i}>
            <line x1={4} x2={92} y1={8 + i * 13} y2={8 + i * 13} stroke={ink} strokeWidth={1} />
            <circle cx={a} cy={8 + i * 13} r={4} fill={blue} />
            <rect x={b - 4} y={4 + i * 13} width={8} height={8} fill={red} />
          </g>
        ))}
      {kind === 'scatter' &&
        [
          [12, 44],
          [22, 36],
          [30, 40],
          [38, 28],
          [46, 30],
          [52, 20],
          [60, 24],
          [68, 14],
          [80, 10],
          [26, 22],
          [72, 34],
        ].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={3.5} fill={i === 8 ? red : blue} />)}
      {kind === 'leaderboard' &&
        [88, 76, 70, 58, 50].map((w, i) => (
          <rect
            key={i}
            x={4}
            y={4 + i * 10}
            width={w}
            height={6}
            rx={3}
            fill={i === 0 ? red : ink}
          />
        ))}
    </svg>
  );
}

const CHARTS = [
  {
    kind: 'card',
    to: '/studio/card',
    title: 'Player card',
    body: 'One skater’s percentile ranks against every forward or defender, the format popularised by public hockey analysts.',
  },
  {
    kind: 'compare',
    to: '/studio/compare',
    title: 'Compare',
    body: 'Up to three skaters side by side on the same percentile scale.',
  },
  {
    kind: 'scatter',
    to: '/studio/scatter',
    title: 'Scatter',
    body: 'Any two metrics against each other, for all 32 teams or hundreds of skaters.',
  },
  {
    kind: 'leaderboard',
    to: '/studio/leaderboard',
    title: 'Leaderboard',
    body: 'The top or bottom 10 to 25 by any metric, filtered by position or team.',
  },
] as const;

export function HomePage() {
  useDocumentTitle('');
  return (
    <div className={styles.page}>
      <section className={styles.hero} aria-labelledby="hero-title">
        <div className={styles.heroText}>
          <h1 id="hero-title" className={styles.headline}>
            Chart any NHL player or team in under a minute.
          </h1>
          <p className={styles.lede}>
            Percentile cards, comparisons, scatter plots and leaderboards, built from public
            play-by-play data. Every chart downloads as an image and shares as a link.
          </p>
          <div className={styles.ctas}>
            <Link className={styles.primary} to="/studio/card">
              Make a player card
            </Link>
            <Link className={styles.secondary} to="/methodology">
              How the numbers work
            </Link>
          </div>
        </div>
        <CatalogGate>{(catalog) => <HeroChart catalog={catalog} />}</CatalogGate>
      </section>

      <section className={styles.section} aria-labelledby="charts-title">
        <h2 id="charts-title">Pick a chart</h2>
        <ul className={styles.tiles}>
          {CHARTS.map((c) => (
            <li key={c.to}>
              <Link to={c.to} className={styles.tile}>
                <Pictogram kind={c.kind} />
                <span className={styles.tileTitle}>{c.title}</span>
                <span className={styles.tileBody}>{c.body}</span>
              </Link>
            </li>
          ))}
        </ul>
      </section>

      <section className={styles.section} aria-labelledby="sources-title">
        <h2 id="sources-title">Where the numbers come from</h2>
        <div className={styles.columns}>
          <p>
            Skater and team statistics, including expected goals, come from{' '}
            <a href="https://moneypuck.com/data.htm">MoneyPuck’s public data</a>. Standings and
            players’ full names come from the NHL’s public statistics service.
          </p>
          <p>
            Data refreshes on a schedule and is cached, so each source is asked politely and rarely.
            Read the <Link to="/methodology">methodology</Link> for definitions of every metric and
            how percentiles are ranked.
          </p>
        </div>
      </section>
    </div>
  );
}
