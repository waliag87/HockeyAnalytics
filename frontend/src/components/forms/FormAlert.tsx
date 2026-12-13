import { useEffect, useRef } from 'react';
import styles from './forms.module.css';

/**
 * A form-level error. It takes focus when it appears, so keyboard and screen reader
 * users land on what went wrong instead of on a button that seemed to do nothing.
 */
export function FormAlert({ message }: { message: string | null }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (message) ref.current?.focus();
  }, [message]);
  if (!message) return null;
  return (
    <div ref={ref} className={styles.alert} role="alert" tabIndex={-1}>
      {message}
    </div>
  );
}
