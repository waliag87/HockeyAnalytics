import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { useDeleteAccount, useSession, useSignOut } from '../../api/account';
import { FormAlert } from '../../components/forms/FormAlert';
import { errorMessage } from '../../components/forms/errorMessage';
import form from '../../components/forms/forms.module.css';
import { ErrorState, Loading } from '../../components/status/Status';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import { SignedOut } from './SignedOut';
import styles from './Account.module.css';

/** Deleting asks once more, in place, with focus on the confirming button. */
function DeleteAccount() {
  const navigate = useNavigate();
  const [confirming, setConfirming] = useState(false);
  const start = useRef<HTMLButtonElement>(null);
  const keeping = useRef(false);
  const remove = useDeleteAccount();

  // After "Keep my account", focus goes back to the button that asked.
  useEffect(() => {
    if (!confirming && keeping.current) {
      keeping.current = false;
      start.current?.focus();
    }
  }, [confirming]);

  const keep = () => {
    keeping.current = true;
    remove.reset();
    setConfirming(false);
  };

  return (
    <section className={styles.dangerPanel} aria-labelledby="delete-account">
      <h2 id="delete-account">Delete account</h2>
      <p>
        This permanently deletes your Iceplot account and every chart you saved. It cannot be
        undone. Links you shared keep working, because a chart lives in its link. Your Google
        account is not affected.
      </p>
      <FormAlert message={remove.isError ? errorMessage(remove.error) : null} />
      {confirming ? (
        <div className={styles.confirm} role="group" aria-label="Delete your account?">
          <button
            type="button"
            className={form.danger}
            disabled={remove.isPending}
            ref={(button) => button?.focus()}
            onClick={() =>
              remove.mutate(undefined, { onSuccess: () => void navigate('/', { replace: true }) })
            }
          >
            Yes, delete my account and charts
          </button>
          <button type="button" className={form.secondary} onClick={keep}>
            Keep my account
          </button>
        </div>
      ) : (
        <div className={form.actions}>
          <button
            ref={start}
            type="button"
            className={form.danger}
            onClick={() => setConfirming(true)}
          >
            Delete account and charts
          </button>
        </div>
      )}
    </section>
  );
}

export function AccountPage() {
  useDocumentTitle('Account');
  const navigate = useNavigate();
  const session = useSession();
  const signOut = useSignOut();

  if (session.isPending) return <Loading label="Checking your account…" />;
  if (session.isError)
    return <ErrorState error={session.error} onRetry={() => void session.refetch()} />;

  return (
    <div className={styles.page}>
      <h1>Account</h1>
      {session.data ? (
        <>
          <section className={styles.panel} aria-labelledby="signed-in">
            <h2 id="signed-in">Signed in with Google</h2>
            <dl className={styles.facts}>
              <dt>Name</dt>
              <dd>{session.data.name}</dd>
              <dt>Email</dt>
              <dd>{session.data.email}</dd>
            </dl>
            <p className={styles.note}>
              Your name and email address come from your Google account and are updated each time
              you sign in.
            </p>
            <FormAlert message={signOut.isError ? errorMessage(signOut.error) : null} />
            <div className={form.actions}>
              <button
                type="button"
                className={form.secondary}
                disabled={signOut.isPending}
                onClick={() => signOut.mutate(undefined, { onSuccess: () => void navigate('/') })}
              >
                Sign out
              </button>
            </div>
          </section>
          <DeleteAccount />
        </>
      ) : (
        <SignedOut title="You are not signed in" next="/account" />
      )}
    </div>
  );
}
