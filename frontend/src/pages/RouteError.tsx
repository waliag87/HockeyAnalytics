import { isRouteErrorResponse, Link, useRouteError } from 'react-router';
import styles from './Prose.module.css';

/** Shown if rendering a page throws: a plain, recoverable message instead of a blank screen. */
export function RouteError() {
  const error = useRouteError();
  const detail = isRouteErrorResponse(error)
    ? `${error.status} ${error.statusText}`
    : error instanceof Error
      ? error.message
      : 'Unknown error';
  return (
    <main className={styles.prose} id="main">
      <h1>Something broke on this page</h1>
      <p className={styles.lede}>
        Reloading usually fixes it. If it keeps happening, the details below will help.
      </p>
      <p>
        <code>{detail}</code>
      </p>
      <p>
        <Link to="/">Go to the home page</Link>
      </p>
    </main>
  );
}
