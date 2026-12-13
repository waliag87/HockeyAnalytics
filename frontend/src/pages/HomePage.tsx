import { useMemo } from 'react';
import { Link } from 'react-router';
import { useTeamTable } from '../api/queries';
import type { Catalog } from '../api/types';
import { BuilderScatter } from '../builder/charts/BuilderScatter';
import { focusPaint } from '../builder/charts/common';
import { ChartIcon } from '../builder/ChartIcon';
import { buildFrame } from '../builder/data';
import { resolveMetric } from '../builder/formula';
import { TEMPLATE_GROUPS } from '../builder/templates';
import { Loading } from '../components/status/Status';
import { useDocumentTitle } from '../hooks/useDocumentTitle';
import { useElementWidth } from '../hooks/useElementWidth';
import { useTheme } from '../theme/useTheme';
import styles from './HomePage.module.css';
import { CatalogGate } from './studio/shared';

const HERO_X = 'xgf_per60';
const HERO_Y = 'xga_per60';

/** The home page's live chart: this season's teams, with the two best at each end in focus. */
function HeroChart({ catalog }: { catalog: Catalog }) {
  const season = catalog.seasons[0];
  const { chart: theme } = useTheme();
  const [ref, width] = useElementWidth<HTMLDivElement>(560);
  const x = resolveMetric(HERO_X, catalog.metrics.team);
  const y = resolveMetric(HERO_Y, catalog.metrics.team);
  const query = useTeamTable(
    season && x && y ? { season: season.id, situation: '5v5', metrics: [HERO_X, HERO_Y] } : null,
  );
  const frame = useMemo(
    () => (query.data && x && y ? buildFrame(query.data, [x, y], []) : null),
    // x and y are rebuilt each render from the same catalog entries.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [query.data],
  );
  if (!season || !x || !y) return null;
  const best = (id: string, sign: number) =>
    [...(frame?.entries ?? [])].sort(
      (a, b) => sign * ((b.values[id] ?? 0) - (a.values[id] ?? 0)),
    )[0]?.id;
  const picks = [best(HERO_X, 1), best(HERO_Y, -1)].filter(
    (id, i, all): id is string => id !== undefined && all.indexOf(id) === i,
  );
  // Say why the two coloured teams are coloured.
  const nameOf = (id: string | undefined) => frame?.entries.find((e) => e.id === id)?.name;
  const [attack, defence] = [nameOf(picks[0]), nameOf(picks[1])];
  const highlighted =
    attack && defence
      ? `In colour: ${attack}, most expected goals for; ${defence}, fewest against.`
      : attack
        ? `In colour: ${attack}, best at both ends.`
        : null;
  const link = `/make?chart=scatter&entity=teams&season=${season.id}&sit=5v5&x=${HERO_X}&y=${HERO_Y}&picks=${picks.join(',')}`;
  return (
    <figure className={styles.heroFigure}>
      <div ref={ref} className={styles.heroCanvas}>
        {frame && frame.entries.length > 0 ? (
          <BuilderScatter
            id="home-hero"
            title="Who controls play at 5-on-5"
            subtitles={[
              `Expected goals for and against per 60 minutes, every team, ${season.label}. Up and right is better.`,
              ...(highlighted ? [highlighted] : []),
            ]}
            entries={frame.entries}
            x={x}
            y={y}
            size={null}
            colorBy="none"
            color={null}
            fit={false}
            medians={frame.medians}
            labelAll
            highlight={new Set(picks)}
            paint={focusPaint(picks, theme)}
            sources={frame.sources}
            width={width}
            theme={theme}
          />
        ) : (
          <Loading label="Loading this season's teams…" />
        )}
      </div>
      <figcaption className={styles.heroCaption}>
        Live from this season’s data. <Link to={link}>Open this chart in the builder</Link> to
        change the metrics or focus on other teams.
      </figcaption>
    </figure>
  );
}

const FEATURED = ['card', 'control', 'rank', 'leaders', 'career', 'team-grid'];
const TEMPLATES = TEMPLATE_GROUPS.flatMap((g) => g.templates);
const CHARTS = FEATURED.map((id) => TEMPLATES.find((t) => t.id === id)).filter(
  (t) => t !== undefined,
);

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
            Scatter plots, rankings, beeswarms, trends and percentile grids from any metric, or your
            own formula. Built from public data; every chart downloads as an image and shares as a
            link.
          </p>
          <div className={styles.ctas}>
            <Link className={styles.primary} to="/make">
              Make a chart
            </Link>
            <Link className={styles.secondary} to="/methodology">
              How the numbers work
            </Link>
          </div>
        </div>
        <CatalogGate>{(catalog) => <HeroChart catalog={catalog} />}</CatalogGate>
      </section>

      <section className={styles.section} aria-labelledby="charts-title">
        <h2 id="charts-title">Start from a template</h2>
        <ul className={styles.tiles}>
          {CHARTS.map((c) => (
            <li key={c.id}>
              <Link to={c.to} className={styles.tile}>
                <span className={styles.pictogram}>
                  <ChartIcon kind={c.icon} />
                </span>
                <span className={styles.tileTitle}>{c.title}</span>
                <span className={styles.tileBody}>{c.description}</span>
              </Link>
            </li>
          ))}
        </ul>
        <p>
          <Link to="/make">See every template</Link>
        </p>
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
