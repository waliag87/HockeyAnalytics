import { useEffect, useId, useState, type ReactNode } from 'react';
import styles from './controls.module.css';

export interface Option<T extends string> {
  value: T;
  label: string;
}

export interface OptionGroup<T extends string> {
  label: string;
  options: Option<T>[];
}

interface SelectFieldProps<T extends string> {
  label: string;
  value: T;
  onChange: (value: T) => void;
  options?: Option<T>[] | undefined;
  groups?: OptionGroup<T>[] | undefined;
  hint?: ReactNode;
  /** Label beside the select rather than above it, for toolbars. */
  compact?: boolean;
}

export function SelectField<T extends string>({
  label,
  value,
  onChange,
  options,
  groups,
  hint,
  compact = false,
}: SelectFieldProps<T>) {
  const id = useId();
  const hintId = `${id}-hint`;
  return (
    <div className={compact ? `${styles.field} ${styles.inline}` : styles.field}>
      <label className={styles.label} htmlFor={id}>
        {label}
      </label>
      <select
        id={id}
        className={styles.select}
        value={value}
        onChange={(e) => onChange(e.target.value as T)}
        aria-describedby={hint ? hintId : undefined}
      >
        {options?.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
        {groups?.map((g) => (
          <optgroup key={g.label} label={g.label}>
            {g.options.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </optgroup>
        ))}
      </select>
      {hint && (
        <p id={hintId} className={styles.hint}>
          {hint}
        </p>
      )}
    </div>
  );
}

interface SegmentedFieldProps<T extends string> {
  legend: string;
  value: T;
  onChange: (value: T) => void;
  options: Option<T>[];
}

/** A radio group drawn as joined segments. Arrow keys work natively. */
export function SegmentedField<T extends string>({
  legend,
  value,
  onChange,
  options,
}: SegmentedFieldProps<T>) {
  const name = useId();
  return (
    <fieldset className={styles.field}>
      <legend className={styles.label}>{legend}</legend>
      <div className={styles.segments}>
        {options.map((o) => (
          <label key={o.value} className={styles.segment}>
            <input
              type="radio"
              name={name}
              value={o.value}
              checked={o.value === value}
              onChange={() => onChange(o.value)}
            />
            <span>{o.label}</span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}

interface NumberFieldProps {
  label: string;
  value: number;
  onCommit: (value: number) => void;
  min: number;
  max: number;
  step?: number;
  suffix?: string;
  hint?: ReactNode;
}

/** A whole number clamped to [min, max], or null for text that is not a number. */
function parseWithin(text: string, min: number, max: number): number | null {
  const parsed = Number(text);
  return text.trim() === '' || !Number.isFinite(parsed)
    ? null
    : Math.min(max, Math.max(min, Math.round(parsed)));
}

/**
 * A number input that commits valid values after a short pause, so typing "250"
 * does not trigger requests for 2 and 25 along the way. Enter or leaving the field
 * commits at once.
 */
export function NumberField({
  label,
  value,
  onCommit,
  min,
  max,
  step = 1,
  suffix,
  hint,
}: NumberFieldProps) {
  const id = useId();
  const hintId = `${id}-hint`;
  const [draft, setDraft] = useState(String(value));
  // When the committed value changes from outside (a reset, a new season), show it.
  const [shown, setShown] = useState(value);
  if (value !== shown) {
    setShown(value);
    setDraft(String(value));
  }

  useEffect(() => {
    const next = parseWithin(draft, min, max);
    if (next === null || next === value) return;
    const timer = setTimeout(() => onCommit(next), 400);
    return () => clearTimeout(timer);
  }, [draft, value, min, max, onCommit]);

  /** Commits straight away (Enter, leaving the field); reverts text that is not a number. */
  const commitNow = () => {
    const next = parseWithin(draft, min, max);
    if (next === null) {
      setDraft(String(value));
      return;
    }
    if (next !== value) onCommit(next);
    if (String(next) !== draft) setDraft(String(next));
  };

  return (
    <div className={styles.field}>
      <label className={styles.label} htmlFor={id}>
        {label}
      </label>
      <div className={styles.inputRow}>
        <input
          id={id}
          className={styles.input}
          type="number"
          inputMode="numeric"
          min={min}
          max={max}
          step={step}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commitNow}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commitNow();
          }}
          aria-describedby={hint ? hintId : undefined}
        />
        {suffix && (
          <span className={styles.suffix} aria-hidden="true">
            {suffix}
          </span>
        )}
      </div>
      {hint && (
        <p id={hintId} className={styles.hint}>
          {hint}
        </p>
      )}
    </div>
  );
}
