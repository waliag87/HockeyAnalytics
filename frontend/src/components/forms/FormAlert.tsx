import { useLayoutEffect, useRef } from 'react';
import styles from './forms.module.css';

/**
 * A form-level error. It takes focus when it appears, so keyboard and screen reader
 * users land on what went wrong instead of on a button that seemed to do nothing.
 * Focus moves in the same commit that shows the alert, so nothing reads the page
 * in between with focus still on the body.
 */
export function FormAlert({ message }: { message: string | null }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (message) ref.current?.focus();
  }, [message]);
  if (!message) return null;
  return (
    <div ref={ref} className={styles.alert} role="alert" tabIndex={-1}>
      {message}
    </div>
  );
}
