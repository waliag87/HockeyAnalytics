import { useState, type SubmitEvent } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router';
import { safeNext, useCreateAccount, useSignIn } from '../../api/account';
import { FormAlert } from '../../components/forms/FormAlert';
import { errorMessage } from '../../components/forms/errorMessage';
import { PasswordField, TextField } from '../../components/forms/TextField';
import form from '../../components/forms/forms.module.css';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import styles from './Account.module.css';

interface Errors {
  username?: string | undefined;
  password?: string | undefined;
}

function useCredentials() {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [errors, setErrors] = useState<Errors>({});
  /** Checks for empty fields; the server checks everything else. */
  const check = (): boolean => {
    const next: Errors = {
      username: username.trim() ? undefined : 'Enter a username.',
      password: password ? undefined : 'Enter a password.',
    };
    setErrors(next);
    return !next.username && !next.password;
  };
  return { username, setUsername, password, setPassword, errors, check };
}

/** Carries `next` between the two pages, so switching does not lose the way back. */
function useNext() {
  const [params] = useSearchParams();
  const raw = params.get('next');
  const next = safeNext(raw);
  const query = raw && next === raw ? `?next=${encodeURIComponent(next)}` : '';
  return { next, query };
}

export function SignInPage() {
  useDocumentTitle('Sign in');
  const navigate = useNavigate();
  const { next, query } = useNext();
  const fields = useCredentials();
  const signIn = useSignIn();

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!fields.check()) return;
    signIn.mutate(
      { username: fields.username, password: fields.password },
      { onSuccess: () => void navigate(next, { replace: true }) },
    );
  };

  return (
    <div className={styles.narrow}>
      <h1>Sign in</h1>
      <p className={styles.lede}>Sign in to save charts and come back to them later.</p>
      <form className={form.form} onSubmit={submit} noValidate>
        <FormAlert message={signIn.isError ? errorMessage(signIn.error) : null} />
        <TextField
          label="Username"
          name="username"
          autoComplete="username"
          value={fields.username}
          onChange={fields.setUsername}
          error={fields.errors.username}
        />
        <PasswordField
          label="Password"
          name="password"
          autoComplete="current-password"
          value={fields.password}
          onChange={fields.setPassword}
          error={fields.errors.password}
        />
        <div className={form.actions}>
          <button type="submit" className={form.submit} disabled={signIn.isPending}>
            {signIn.isPending ? 'Signing in…' : 'Sign in'}
          </button>
        </div>
      </form>
      <p className={styles.switch}>
        New to Iceplot? <Link to={`/create-account${query}`}>Create an account</Link>
      </p>
    </div>
  );
}

export function CreateAccountPage() {
  useDocumentTitle('Create an account');
  const navigate = useNavigate();
  const { next, query } = useNext();
  const fields = useCredentials();
  const create = useCreateAccount();

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!fields.check()) return;
    create.mutate(
      { username: fields.username, password: fields.password },
      { onSuccess: () => void navigate(next, { replace: true }) },
    );
  };

  return (
    <div className={styles.narrow}>
      <h1>Create an account</h1>
      <p className={styles.lede}>
        An account keeps your charts in one place. It needs only a username and a password: no email
        address.
      </p>
      <form className={form.form} onSubmit={submit} noValidate>
        <FormAlert message={create.isError ? errorMessage(create.error) : null} />
        <TextField
          label="Username"
          name="username"
          autoComplete="username"
          hint="3 to 32 letters, numbers, dots, dashes or underscores."
          maxLength={32}
          value={fields.username}
          onChange={fields.setUsername}
          error={fields.errors.username}
        />
        <PasswordField
          label="Password"
          name="new-password"
          autoComplete="new-password"
          hint="At least 8 characters. A short phrase is easy to remember and hard to guess."
          value={fields.password}
          onChange={fields.setPassword}
          error={fields.errors.password}
        />
        <div className={form.actions}>
          <button type="submit" className={form.submit} disabled={create.isPending}>
            {create.isPending ? 'Creating account…' : 'Create account'}
          </button>
        </div>
      </form>
      <p className={styles.switch}>
        Already have an account? <Link to={`/sign-in${query}`}>Sign in</Link>
      </p>
    </div>
  );
}
