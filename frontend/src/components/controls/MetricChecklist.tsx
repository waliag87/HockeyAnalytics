import { useId } from 'react';
import type { MetricDef } from '../../api/types';
import styles from './controls.module.css';

interface Props {
  legend: string;
  metrics: readonly MetricDef[];
  selected: readonly string[];
  onChange: (ids: string[]) => void;
  max: number;
}

/** Grouped checkboxes for choosing several metrics. Keeps catalog order. */
export function MetricChecklist({ legend, metrics, selected, onChange, max }: Props) {
  const statusId = useId();
  const full = selected.length >= max;
  const groups = new Map<string, MetricDef[]>();
  for (const metric of metrics) {
    groups.set(metric.category_label, [...(groups.get(metric.category_label) ?? []), metric]);
  }
  const toggle = (id: string, on: boolean) => {
    const next = new Set(selected);
    if (on) next.add(id);
    else next.delete(id);
    onChange(metrics.map((m) => m.id).filter((m) => next.has(m)));
  };

  return (
    <fieldset className={styles.field} aria-describedby={statusId}>
      <legend className={styles.label}>{legend}</legend>
      <p id={statusId} className={styles.hint} aria-live="polite">
        {selected.length} of {max} chosen.
        {full && ' Clear one to add another.'}
        {selected.length === 0 && ' Choose at least one.'}
      </p>
      <div className={styles.checklist}>
        {[...groups].map(([category, items]) => (
          <fieldset key={category} className={styles.group}>
            <legend className={styles.groupTitle}>{category}</legend>
            {items.map((metric) => {
              const checked = selected.includes(metric.id);
              return (
                <label key={metric.id} className={styles.check}>
                  <input
                    type="checkbox"
                    checked={checked}
                    disabled={!checked && full}
                    onChange={(e) => toggle(metric.id, e.target.checked)}
                  />
                  <span>
                    {metric.label} <span className={styles.abbr}>({metric.short_label})</span>
                  </span>
                </label>
              );
            })}
          </fieldset>
        ))}
      </div>
    </fieldset>
  );
}
