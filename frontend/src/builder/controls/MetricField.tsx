import { useId, useState } from 'react';
import type { MetricDef } from '../../api/types';
import { SelectField } from '../../components/controls/fields';
import { metricOptions } from './metricOptions';
import { metricGroups } from '../../pages/studio/options';
import { OPS, formulaId, parseFormula, partnerOf, resolveMetric, type Op } from '../formula';
import styles from './BuilderControls.module.css';

interface FormulaEditorProps {
  defs: readonly MetricDef[];
  /** The formula being edited, if the field holds one. */
  initial: string | null;
  /** A catalog metric to start from when building a new formula. */
  seed?: string | undefined;
  onApply: (id: string) => void;
  onCancel: () => void;
}

/** Combines two catalog metrics with one operation into a new metric. */
export function FormulaEditor({ defs, initial, seed, onApply, onCancel }: FormulaEditorProps) {
  const name = useId();
  const parsed = initial ? parseFormula(initial) : null;
  const start = parsed?.a ?? (seed && defs.some((d) => d.id === seed) ? seed : defs[0]?.id) ?? '';
  const [a, setA] = useState(start);
  const partner = partnerOf(start, defs);
  // Goals against expected goals reads best as a difference; for/against as a ratio.
  const [op, setOp] = useState<Op>(parsed?.op ?? (partner && /^goals/.test(start) ? 'sub' : 'div'));
  const [b, setB] = useState(parsed?.b ?? partner ?? '');
  const groups = metricGroups(defs);
  const preview = resolveMetric(formulaId({ op, a, b }), defs);
  return (
    <div className={styles.formula}>
      <SelectField label="First metric" value={a} onChange={setA} groups={groups} />
      <fieldset className={styles.ops}>
        <legend className={styles.opsLegend}>Operation</legend>
        <div className={styles.opRow}>
          {OPS.map((o) => (
            <label key={o.op} className={styles.op}>
              <input
                type="radio"
                name={name}
                value={o.op}
                checked={op === o.op}
                onChange={() => setOp(o.op)}
              />
              <span aria-hidden="true">{o.symbol}</span>
              <span className="visually-hidden">{o.label}</span>
            </label>
          ))}
        </div>
      </fieldset>
      <SelectField
        label="Second metric"
        value={b}
        onChange={setB}
        options={b ? undefined : [{ value: '', label: 'Choose a metric' }]}
        groups={groups}
      />
      <p className={styles.preview} aria-live="polite">
        {preview ? (
          <>
            New metric: <strong>{preview.def.label}</strong>
          </>
        ) : (
          'Choose two metrics.'
        )}
      </p>
      <div className={styles.formulaActions}>
        <button
          type="button"
          className={styles.primary}
          disabled={!preview || !b || a === b}
          onClick={() => preview && onApply(preview.id)}
        >
          Use formula
        </button>
        <button type="button" className={styles.quiet} onClick={onCancel}>
          Cancel
        </button>
      </div>
      {a === b && b !== '' && <p className={styles.note}>Choose two different metrics.</p>}
    </div>
  );
}

interface MetricFieldProps {
  label: string;
  defs: readonly MetricDef[];
  value: string;
  onChange: (id: string) => void;
  /** Offer "None" as the first choice (optional encodings such as size). */
  optional?: boolean;
  hint?: string;
}

/** A metric select that can also hold a custom formula, with an editor to build one. */
export function MetricField({
  label,
  defs,
  value,
  onChange,
  optional = false,
  hint,
}: MetricFieldProps) {
  const [editing, setEditing] = useState(false);
  const isFormula = parseFormula(value) !== null;
  const groups = metricOptions(defs, [value]);
  return (
    <div className={styles.metricField}>
      <SelectField
        label={label}
        value={value}
        onChange={onChange}
        options={optional ? [{ value: '', label: 'None' }] : undefined}
        groups={groups}
        hint={hint}
      />
      <button
        type="button"
        className={styles.disclosure}
        aria-expanded={editing}
        onClick={() => setEditing((on) => !on)}
      >
        {isFormula ? 'Edit formula' : 'Combine two metrics'}{' '}
        <span className="visually-hidden">for {label.toLowerCase()}</span>
      </button>
      {editing && (
        <FormulaEditor
          defs={defs}
          initial={isFormula ? value : null}
          seed={value}
          onApply={(id) => {
            onChange(id);
            setEditing(false);
          }}
          onCancel={() => setEditing(false)}
        />
      )}
    </div>
  );
}
