import { Link } from 'react-router';
import { useDocumentTitle } from '../hooks/useDocumentTitle';
import styles from './Prose.module.css';

export function NotFoundPage() {
  useDocumentTitle('Page not found');
  return (
    <article className={styles.prose}>
      <h1>That page doesn’t exist</h1>
      <p className={styles.lede}>The link may be mistyped, or the page may have moved.</p>
      <p>
        Start from the <Link to="/">home page</Link>, or go straight to the{' '}
        <Link to="/studio/card">player card studio</Link>.
      </p>
    </article>
  );
}
