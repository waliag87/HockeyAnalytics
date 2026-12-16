import { Link } from 'react-router';
import { EmptyState } from '../../components/status/Status';

/** What a signed-out visitor sees on a page that needs an account. */
export function SignedOut({ title, next }: { title: string; next: string }) {
  return (
    <EmptyState title={title}>
      <p>
        <Link to={`/sign-in?next=${encodeURIComponent(next)}`}>Sign in</Link> with your Google
        account to keep charts here.
      </p>
    </EmptyState>
  );
}
