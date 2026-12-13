import { Link } from 'react-router';
import type { Catalog, MetricDef } from '../api/types';
import { useDocumentTitle } from '../hooks/useDocumentTitle';
import styles from './Prose.module.css';
import { CatalogGate } from './studio/shared';

const POLARITY_TEXT: Record<MetricDef['polarity'], string> = {
  higher_is_better: 'Higher is better.',
  lower_is_better: 'Lower is better; percentiles are flipped so a high percentile is still good.',
  neutral: 'Context, not quality: drawn in grey.',
};

function Glossary({
  title,
  id,
  metrics,
}: {
  title: string;
  id: string;
  metrics: readonly MetricDef[];
}) {
  const groups = new Map<string, MetricDef[]>();
  for (const m of metrics)
    groups.set(m.category_label, [...(groups.get(m.category_label) ?? []), m]);
  return (
    <section aria-labelledby={id}>
      <h2 id={id}>{title}</h2>
      {[...groups].map(([category, defs]) => (
        <div key={category} className={styles.group}>
          <h3>{category}</h3>
          <dl className={styles.glossary}>
            {defs.map((d) => (
              <div key={d.id}>
                <dt>
                  {d.label} <span className={styles.short}>({d.short_label})</span>
                </dt>
                <dd>
                  {d.description} {POLARITY_TEXT[d.polarity]}
                </dd>
              </div>
            ))}
          </dl>
        </div>
      ))}
    </section>
  );
}

function SeasonSources({ catalog }: { catalog: Catalog }) {
  return (
    <ul>
      {catalog.seasons.map((s) => (
        <li key={s.id}>
          {s.label}: {s.skaters} skater records from{' '}
          {s.sources.map((src) => src.name).join(' and ')}, refreshed{' '}
          <time dateTime={s.generated_at}>
            {new Date(s.generated_at).toLocaleDateString('en-CA', { dateStyle: 'long' })}
          </time>
          .
        </li>
      ))}
    </ul>
  );
}

export function MethodologyPage() {
  useDocumentTitle('Methodology');
  return (
    <article className={styles.prose}>
      <h1>Methodology</h1>
      <p className={styles.lede}>
        What every number means, where it comes from, and how a player’s rank is worked out. If a
        chart surprises you, the answer is usually here.
      </p>

      <section aria-labelledby="percentiles">
        <h2 id="percentiles">How percentiles work</h2>
        <p>
          A percentile is the share of a peer group that a player is ahead of. A 90th-percentile
          forward has a better value than 90% of the forwards in the comparison.
        </p>
        <ul>
          <li>
            <strong>Peers are position groups.</strong> Forwards are ranked against forwards and
            defenders against defenders, across the whole league. Filtering a chart to one team
            never changes anyone’s percentile.
          </li>
          <li>
            <strong>Only regulars count.</strong> The peer group includes skaters who played at
            least the ice-time minimum in the chosen game state. The suggested minimum is a quarter
            of the season’s highest ice time, so it grows as the season goes on. A player below the
            minimum can still be charted, and the chart says so.
          </li>
          <li>
            <strong>Ties split the difference.</strong> Players with equal values share a rank
            halfway between them (the mid-rank method), so ties never inflate or deflate a
            percentile.
          </li>
          <li>
            <strong>Good is always high.</strong> For metrics where lower is better, such as
            expected goals against, the percentile is flipped. Long red bars are always good news.
          </li>
        </ul>
      </section>

      <section aria-labelledby="rates">
        <h2 id="rates">Rates, shares and game states</h2>
        <p>
          <strong>Per 60</strong> rates divide a count by ice time and multiply by 60, so a player
          who skates 12 minutes a night can be compared with one who skates 22.{' '}
          <strong>Shares</strong> (such as xGF%) are the team’s portion of events while a player is
          on the ice: for ÷ (for + against). <strong>Relative</strong> metrics subtract the team’s
          share while the player is on the bench.
        </p>
        <p>
          Every chart is drawn for one game state: <strong>5-on-5</strong> (the fairest comparison),{' '}
          <strong>all situations</strong>, the <strong>5-on-4 power play</strong> or the{' '}
          <strong>4-on-5 penalty kill</strong>.
        </p>
        <p>
          <strong>Expected goals</strong> estimate how likely each shot was to score from where and
          how it was taken. They come from MoneyPuck’s public model, which is trained on NHL
          play-by-play data.
        </p>
      </section>

      <section aria-labelledby="sources">
        <h2 id="sources">Sources</h2>
        <p>
          Iceplot collects season summaries from public sites on a schedule, keeps a cached copy,
          and asks each site no more than once every few seconds. It identifies itself honestly in
          every request.
        </p>
        <ul>
          <li>
            <a href="https://moneypuck.com/data.htm">MoneyPuck</a>: skater and team statistics,
            including expected goals.
          </li>
          <li>
            The NHL’s public statistics service: standings, team names and players’ full names (with
            accents, which the MoneyPuck files leave out).
          </li>
          <li>
            <a href="https://www.naturalstattrick.com/">Natural Stat Trick</a>: the site blocks
            automated requests, so Iceplot does not scrape it. Whoever runs Iceplot can save its
            tables from a browser and import them; a season built that way credits Natural Stat
            Trick. Charts credit only the sources they actually use.
          </li>
        </ul>
        <CatalogGate>{(catalog) => <SeasonSources catalog={catalog} />}</CatalogGate>
      </section>

      <CatalogGate>
        {(catalog) => (
          <>
            <Glossary title="Skater metrics" id="skater-metrics" metrics={catalog.metrics.skater} />
            <Glossary title="Team metrics" id="team-metrics" metrics={catalog.metrics.team} />
          </>
        )}
      </CatalogGate>

      <p>
        Ready to try it? <Link to="/studio/card">Make a player card</Link>.
      </p>
    </article>
  );
}
