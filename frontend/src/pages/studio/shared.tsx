import { useCallback, type ReactNode } from 'react';
import { useCatalog } from '../../api/queries';
import type { Catalog, Situation } from '../../api/types';
import { NumberField, SelectField } from '../../components/controls/fields';
import { ErrorState, Loading } from '../../components/status/Status';
import { effectiveMinToi, seasonInfo } from '../../lib/chartState';
import styles from './Studio.module.css';

/** Renders children once the catalog has loaded; shows loading and error states otherwise. */
export function CatalogGate({ children }: { children: (catalog: Catalog) => ReactNode }) {
  const catalog = useCatalog();
  if (catalog.isPending) return <Loading label="Loading seasons and metrics…" />;
  if (catalog.isError)
    return <ErrorState error={catalog.error} onRetry={() => void catalog.refetch()} />;
  if (catalog.data.seasons.length === 0) {
    return (
      <ErrorState
        error={
          new Error(
            'No seasons have been loaded yet. Run "iceplot ingest" on the server, then reload this page.',
          )
        }
      />
    );
  }
  return <>{children(catalog.data)}</>;
}

interface BaseState {
  season: number;
  situation: Situation;
  minToi: number | null;
}

interface BaseControlsProps {
  catalog: Catalog;
  state: BaseState;
  onChange: (patch: Partial<BaseState>) => void;
  /** Teams have no ice-time minimum. */
  showMinToi?: boolean;
}

/** Season, game state and ice-time minimum: the controls every chart shares. */
export function BaseControls({ catalog, state, onChange, showMinToi = true }: BaseControlsProps) {
  const season = seasonInfo(catalog, state.season);
  const suggestion = season?.suggested_min_toi[state.situation] ?? 0;
  const commitMinToi = useCallback((minToi: number) => onChange({ minToi }), [onChange]);
  return (
    <>
      <SelectField
        label="Season"
        value={String(state.season)}
        // A new season or game state has a different suggested minimum, so the
        // user's own minimum is cleared along with it.
        onChange={(value) => onChange({ season: Number(value), minToi: null })}
        options={catalog.seasons.map((s) => ({
          value: String(s.id),
          label: `${s.label} regular season`,
        }))}
      />
      <SelectField<Situation>
        label="Game state"
        value={state.situation}
        onChange={(situation) => onChange({ situation, minToi: null })}
        options={catalog.situations
          .filter((s) => season?.situations.includes(s.id) ?? true)
          .map((s) => ({ value: s.id, label: s.label }))}
      />
      {showMinToi && (
        <NumberField
          label="Minimum ice time"
          value={effectiveMinToi(state, catalog)}
          onCommit={commitMinToi}
          min={0}
          max={5000}
          step={10}
          suffix="minutes"
          hint={
            state.minToi === null ? (
              `The suggested minimum for this season and game state. Lower it to include more players.`
            ) : (
              <>
                The suggestion is {suggestion} minutes.{' '}
                <button
                  type="button"
                  className={styles.inlineButton}
                  onClick={() => onChange({ minToi: null })}
                >
                  Use {suggestion} minutes
                </button>
              </>
            )
          }
        />
      )}
    </>
  );
}

interface StudioLayoutProps {
  title: string;
  intro: string;
  controls: ReactNode;
  children: ReactNode;
}

export function StudioLayout({ title, intro, controls, children }: StudioLayoutProps) {
  return (
    <div className={styles.studio}>
      <header className={styles.head}>
        <h1>{title}</h1>
        <p>{intro}</p>
      </header>
      {/* The chart first in reading order; the grid puts settings on the left. */}
      <section className={styles.output} aria-labelledby="chart-heading">
        <h2 id="chart-heading" className="visually-hidden">
          Chart
        </h2>
        {children}
      </section>
      <section className={styles.controls} aria-labelledby="settings-heading">
        <h2 id="settings-heading" className={styles.panelTitle}>
          Settings
        </h2>
        <div className={styles.controlStack}>{controls}</div>
      </section>
    </div>
  );
}

interface ChipListProps {
  label: string;
  items: readonly { id: string; label: string; swatch?: ReactNode }[];
  onRemove: (id: string) => void;
}

/** Removable selections (compared players, highlighted points). */
export function ChipList({ label, items, onRemove }: ChipListProps) {
  if (items.length === 0) return null;
  return (
    <ul className={styles.chips} aria-label={label}>
      {items.map((item) => (
        <li key={item.id} className={styles.chip}>
          {item.swatch}
          <span>{item.label}</span>
          <button
            type="button"
            className={styles.chipRemove}
            onClick={() => onRemove(item.id)}
            aria-label={`Remove ${item.label}`}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
              <path
                d="M4 4l8 8M12 4l-8 8"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
              />
            </svg>
          </button>
        </li>
      ))}
    </ul>
  );
}
