import { useState, type SubmitEvent } from 'react';
import { useNavigate } from 'react-router';
import { useChangePassword, useDeleteAccount, useSession, useSignOut } from '../../api/account';
import { FormAlert } from '../../components/forms/FormAlert';
import { errorMessage } from '../../components/forms/errorMessage';
import { PasswordField } from '../../components/forms/TextField';
import form from '../../components/forms/forms.module.css';
import { ErrorState, Loading } from '../../components/status/Status';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import { SignedOut } from './SignedOut';
import styles from './Account.module.css';

function ChangePassword() {
  const [current, setCurrent] = useState('');
  const [next, setNext] = useState('');
  const [missing, setMissing] = useState<{ current?: string; next?: string }>({});
  const change = useChangePassword();

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    const errors = {
      ...(current ? {} : { current: 'Enter your current password.' }),
      ...(next ? {} : { next: 'Enter a new password.' }),
    };
    setMissing(errors);
    if (errors.current ?? errors.next) return;
    change.mutate(
      { currentPassword: current, newPassword: next },
      {
        onSuccess: () => {
          setCurrent('');
          setNext('');
        },
      },
    );
  };

  return (
    <section className={styles.panel} aria-labelledby="change-password">
      <h2 id="change-password">Change password</h2>
      <form className={form.form} onSubmit={submit} noValidate>
        <FormAlert message={change.isError ? errorMessage(change.error) : null} />
        <PasswordField
          label="Current password"
          autoComplete="current-password"
          value={current}
          onChange={setCurrent}
          error={missing.current}
        />
        <PasswordField
          label="New password"
          autoComplete="new-password"
          hint="At least 8 characters."
          value={next}
          onChange={setNext}
          error={missing.next}
        />
        <div className={form.actions}>
          <button type="submit" className={form.submit} disabled={change.isPending}>
            Change password
          </button>
        </div>
        <p role="status" className={styles.success}>
          {change.isSuccess && 'Password changed. Any other devices were signed out.'}
        </p>
      </form>
    </section>
  );
}

function DeleteAccount() {
  const navigate = useNavigate();
  const [password, setPassword] = useState('');
  const [missing, setMissing] = useState<string>();
  const remove = useDeleteAccount();

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    setMissing(password ? undefined : 'Enter your password to confirm.');
    if (!password) return;
    remove.mutate(password, { onSuccess: () => void navigate('/', { replace: true }) });
  };

  return (
    <section className={styles.dangerPanel} aria-labelledby="delete-account">
      <h2 id="delete-account">Delete account</h2>
      <p>
        This permanently deletes your account and every chart you saved. It cannot be undone. Links
        you shared keep working, because a chart lives in its link.
      </p>
      <form className={form.form} onSubmit={submit} noValidate>
        <FormAlert message={remove.isError ? errorMessage(remove.error) : null} />
        <PasswordField
          label="Your password"
          autoComplete="current-password"
          value={password}
          onChange={setPassword}
          error={missing}
        />
        <div className={form.actions}>
          <button type="submit" className={form.danger} disabled={remove.isPending}>
            Delete account and charts
          </button>
        </div>
      </form>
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
            <h2 id="signed-in">Signed in</h2>
            <dl className={styles.facts}>
              <dt>Username</dt>
              <dd>{session.data.username}</dd>
              <dt>Member since</dt>
              <dd>
                {new Date(session.data.createdAt).toLocaleDateString('en-CA', {
                  dateStyle: 'long',
                })}
              </dd>
            </dl>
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
          <ChangePassword />
          <DeleteAccount />
        </>
      ) : (
        <SignedOut title="You are not signed in" next="/account" />
      )}
    </div>
  );
}
