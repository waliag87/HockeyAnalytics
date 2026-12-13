import { useEffect, useRef, useState, type SubmitEvent } from 'react';
import { Link } from 'react-router';
import {
  chartPath,
  useDeleteChart,
  useRenameChart,
  useSavedCharts,
  useSession,
  type SavedChart,
} from '../../api/account';
import { FormAlert } from '../../components/forms/FormAlert';
import { errorMessage } from '../../components/forms/errorMessage';
import { TextField } from '../../components/forms/TextField';
import { EmptyState, ErrorState, Loading } from '../../components/status/Status';
import { useDocumentTitle } from '../../hooks/useDocumentTitle';
import { KIND_LABEL } from './kinds';
import { SignedOut } from './SignedOut';
import styles from './Account.module.css';

const savedOn = (iso: string) => new Date(iso).toLocaleDateString('en-CA', { dateStyle: 'medium' });

interface ItemProps {
  chart: SavedChart;
  onDone: (message: string) => void;
}

function ChartItem({ chart, onDone }: ItemProps) {
  const [mode, setMode] = useState<'view' | 'rename' | 'confirm'>('view');
  const [title, setTitle] = useState(chart.title);
  const renameButton = useRef<HTMLButtonElement>(null);
  const deleteButton = useRef<HTMLButtonElement>(null);
  const rename = useRenameChart();
  const remove = useDeleteChart();

  // Which button gets focus back once the row returns to its normal view.
  const returnFocus = useRef<'rename' | 'delete' | null>(null);
  useEffect(() => {
    if (mode !== 'view' || !returnFocus.current) return;
    (returnFocus.current === 'rename' ? renameButton : deleteButton).current?.focus();
    returnFocus.current = null;
  }, [mode]);

  const back = (focus: 'rename' | 'delete') => {
    returnFocus.current = focus;
    setMode('view');
    rename.reset();
    remove.reset();
  };

  const submitRename = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    rename.mutate(
      { id: chart.id, title },
      {
        onSuccess: (saved) => {
          onDone(`Renamed to “${saved.title}”.`);
          back('rename');
        },
      },
    );
  };

  const confirmDelete = () => {
    remove.mutate(chart.id, { onSuccess: () => onDone(`Deleted “${chart.title}”.`) });
  };

  return (
    <li className={styles.item} data-kind={chart.kind}>
      <div className={styles.itemText}>
        <Link className={styles.itemTitle} to={chartPath(chart)}>
          {chart.title}
        </Link>
        <p className={styles.meta}>
          {KIND_LABEL[chart.kind]}, saved {savedOn(chart.updatedAt)}
        </p>
      </div>
      {mode === 'view' && (
        <div className={styles.itemActions}>
          <button
            ref={renameButton}
            type="button"
            className={styles.small}
            onClick={() => {
              setTitle(chart.title);
              setMode('rename');
            }}
          >
            Rename <span className="visually-hidden">{chart.title}</span>
          </button>
          <button
            ref={deleteButton}
            type="button"
            className={styles.smallDanger}
            onClick={() => setMode('confirm')}
          >
            Delete <span className="visually-hidden">{chart.title}</span>
          </button>
        </div>
      )}
      {mode === 'rename' && (
        <form className={styles.rename} onSubmit={submitRename}>
          <FormAlert message={rename.isError ? errorMessage(rename.error) : null} />
          <TextField
            label={`New name for “${chart.title}”`}
            autoComplete="off"
            maxLength={120}
            value={title}
            onChange={setTitle}
            inputRef={(input) => input?.focus()}
          />
          <button type="submit" className={styles.smallPrimary} disabled={rename.isPending}>
            Save name
          </button>
          <button type="button" className={styles.small} onClick={() => back('rename')}>
            Cancel
          </button>
        </form>
      )}
      {mode === 'confirm' && (
        <div className={styles.confirm} role="group" aria-label={`Delete “${chart.title}”?`}>
          <FormAlert message={remove.isError ? errorMessage(remove.error) : null} />
          <button
            type="button"
            className={styles.smallDanger}
            disabled={remove.isPending}
            onClick={confirmDelete}
            ref={(button) => button?.focus()}
          >
            Yes, delete “{chart.title}”
          </button>
          <button type="button" className={styles.small} onClick={() => back('delete')}>
            Keep it
          </button>
        </div>
      )}
    </li>
  );
}

export function MyChartsPage() {
  useDocumentTitle('My charts');
  const session = useSession();
  const signedIn = Boolean(session.data);
  const charts = useSavedCharts(signedIn);
  const [message, setMessage] = useState('');
  const heading = useRef<HTMLHeadingElement>(null);

  const onDone = (text: string) => {
    setMessage(text);
    // A deleted row takes its buttons with it; give focus a stable home.
    if (text.startsWith('Deleted')) heading.current?.focus();
  };

  let body;
  if (session.isPending) body = <Loading label="Checking your account…" />;
  else if (session.isError)
    body = <ErrorState error={session.error} onRetry={() => void session.refetch()} />;
  else if (!signedIn)
    body = <SignedOut title="Sign in to see your saved charts" next="/my-charts" />;
  else if (charts.isPending) body = <Loading label="Loading your charts…" />;
  else if (charts.isError)
    body = <ErrorState error={charts.error} onRetry={() => void charts.refetch()} />;
  else if (charts.data.length === 0)
    body = (
      <EmptyState title="No saved charts yet">
        <p>
          Build a chart in any studio, then choose <strong>Save to My charts</strong> under it.
          Start with a <Link to="/studio/card">player card</Link> or a{' '}
          <Link to="/studio/scatter">scatter plot</Link>.
        </p>
      </EmptyState>
    );
  else
    body = (
      <ul className={styles.list} aria-label="Saved charts">
        {charts.data.map((chart) => (
          <ChartItem key={chart.id} chart={chart} onDone={onDone} />
        ))}
      </ul>
    );

  return (
    <div className={styles.page}>
      <div className={styles.header}>
        <h1 ref={heading} tabIndex={-1}>
          My charts
        </h1>
        {signedIn && charts.data && charts.data.length > 0 && (
          <p className={styles.meta}>
            {charts.data.length} saved {charts.data.length === 1 ? 'chart' : 'charts'}
          </p>
        )}
      </div>
      <p className={styles.status} role="status">
        {message}
      </p>
      {body}
    </div>
  );
}
