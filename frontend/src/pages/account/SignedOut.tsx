import { Link } from 'react-router';
import { EmptyState } from '../../components/status/Status';

/** What a signed-out visitor sees on a page that needs an account. */
export function SignedOut({ title, next }: { title: string; next: string }) {
  const query = `?next=${encodeURIComponent(next)}`;
  return (
    <EmptyState title={title}>
      <p>
        <Link to={`/sign-in${query}`}>Sign in</Link> or{' '}
        <Link to={`/create-account${query}`}>create an account</Link>. It takes a username and a
        password, nothing more.
      </p>
    </EmptyState>
  );
}
