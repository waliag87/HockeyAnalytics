import { useId, useState } from 'react';
import type { MetricDef } from '../../api/types';
import { resolveMetric } from '../formula';
import { FormulaEditor } from './MetricField';
import { metricOptions } from './metricOptions';
import styles from './BuilderControls.module.css';

interface Props {
  legend: string;
  defs: readonly MetricDef[];
  value: readonly string[];
  onChange: (ids: string[]) => void;
  max: number;
}

/** An ordered list of metrics (heatmap columns): add, reorder, remove, or add a formula. */
export function MetricListField({ legend, defs, value, onChange, max }: Props) {
  const addId = useId();
  const statusId = useId();
  const [formula, setFormula] = useState(false);
  const full = value.length >= max;
  const groups = metricOptions(defs, value).map((g) => ({
    ...g,
    options: g.options.filter((o) => !value.includes(o.value)),
  }));
  const move = (from: number, to: number) => {
    const next = [...value];
    const [item] = next.splice(from, 1);
    if (item !== undefined) next.splice(to, 0, item);
    onChange(next);
  };
  const add = (id: string) => {
    if (id && !value.includes(id) && !full) onChange([...value, id]);
  };

  return (
    <fieldset className={styles.list} aria-describedby={statusId}>
      <legend className={styles.legend}>{legend}</legend>
      <p id={statusId} className={styles.hint} aria-live="polite">
        {value.length} of {max} columns.{full && ' Remove one to add another.'}
      </p>
      <ol className={styles.items}>
        {value.map((id, i) => {
          const label = resolveMetric(id, defs)?.def.label ?? id;
          return (
            <li key={id} className={styles.item}>
              <span className={styles.itemLabel}>{label}</span>
              <button
                type="button"
                className={styles.iconButton}
                disabled={i === 0}
                onClick={() => move(i, i - 1)}
                aria-label={`Move ${label} left`}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
                  <path
                    d="m14 6-6 6 6 6"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="2"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </button>
              <button
                type="button"
                className={styles.iconButton}
                disabled={i === value.length - 1}
                onClick={() => move(i, i + 1)}
                aria-label={`Move ${label} right`}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
                  <path
                    d="m10 6 6 6-6 6"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="2"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </button>
              <button
                type="button"
                className={styles.iconButton}
                disabled={value.length === 1}
                onClick={() => onChange(value.filter((v) => v !== id))}
                aria-label={`Remove ${label}`}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
                  <path
                    d="M6 6l12 12M18 6 6 18"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="2"
                    strokeLinecap="round"
                  />
                </svg>
              </button>
            </li>
          );
        })}
      </ol>
      <label className={styles.legend} htmlFor={addId}>
        Add a column
      </label>
      <select
        id={addId}
        className={styles.select}
        value=""
        disabled={full}
        onChange={(e) => add(e.target.value)}
      >
        <option value="">Choose a metric</option>
        {groups.map((g) => (
          <optgroup key={g.label} label={g.label}>
            {g.options.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </optgroup>
        ))}
      </select>
      <button
        type="button"
        className={styles.disclosure}
        aria-expanded={formula}
        disabled={full}
        onClick={() => setFormula((on) => !on)}
      >
        Add a formula column
      </button>
      {formula && (
        <FormulaEditor
          defs={defs}
          initial={null}
          onApply={(id) => {
            add(id);
            setFormula(false);
          }}
          onCancel={() => setFormula(false)}
        />
      )}
    </fieldset>
  );
}
