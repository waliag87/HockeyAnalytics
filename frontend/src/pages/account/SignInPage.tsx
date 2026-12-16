import { useSearchParams } from 'react-router';
import { googleSignInUrl, safeNext } from '../../api/account';
import { FormAlert } from '../../components/forms/FormAlert';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import { GoogleButton } from './GoogleButton';
import styles from './Account.module.css';

/** What the server's `?error=` codes mean, in words. */
const PROBLEMS: Record<string, string> = {
  cancelled: 'Signing in was cancelled, so nothing changed. You can try again whenever you like.',
  failed: 'Signing in with Google didn’t work this time. Please try again.',
  unavailable: 'Sign in with Google isn’t available right now. Please try again later.',
  limited:
    'There have been too many sign-in attempts from your network. Wait a few minutes, then try again.',
};

export function SignInPage() {
  useDocumentTitle('Sign in');
  const [params] = useSearchParams();
  const next = safeNext(params.get('next'));
  const error = params.get('error');
  const problem = error === null ? null : (PROBLEMS[error] ?? PROBLEMS.failed ?? null);

  return (
    <div className={styles.narrow}>
      <h1>Sign in</h1>
      <p className={styles.lede}>Sign in to save charts and come back to them later.</p>
      <FormAlert message={problem} />
      <div className={styles.signIn}>
        <GoogleButton href={googleSignInUrl(next)} />
      </div>
      <p className={styles.note}>
        Iceplot uses your Google account only to recognise you. It keeps your name, your email
        address and Google’s ID for your account, and nothing else. Your Google password is never
        shared with Iceplot.
      </p>
    </div>
  );
}
