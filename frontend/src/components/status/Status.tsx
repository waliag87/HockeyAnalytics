import type { ReactNode } from 'react';
import { ApiError } from '../../api/client';
import styles from './Status.module.css';

export function Loading({ label = 'Loading chart data…' }: { label?: string }) {
  return (
    <div className={styles.loading} role="status">
      {label}
    </div>
  );
}

export function ErrorState({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  const detail =
    error instanceof ApiError
      ? error.detail
      : error instanceof Error
        ? error.message
        : 'Something went wrong.';
  const title =
    error instanceof ApiError && error.status === 404
      ? 'Nothing to show for this selection'
      : 'The chart could not load';
  return (
    <div className={`${styles.panel} ${styles.error}`} role="alert">
      <h2>{title}</h2>
      <p>{detail}</p>
      {onRetry && (
        <button type="button" className={styles.retry} onClick={onRetry}>
          Try again
        </button>
      )}
    </div>
  );
}

export function EmptyState({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className={styles.panel}>
      <h2>{title}</h2>
      {children}
    </div>
  );
}
