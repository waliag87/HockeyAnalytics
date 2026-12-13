import { useId, useRef, useState, type ReactNode } from 'react';
import { Link, useLocation } from 'react-router';
import { useSaveChart, useSession, type ChartKind } from '../../api/account';
import { errorMessage } from '../forms/errorMessage';
import { useElementWidth } from '../../hooks/useElementWidth';
import {
  downloadBlob,
  embeddedFontCss,
  exportScale,
  serializeSvg,
  slugify,
  svgToPng,
} from '../../lib/exportChart';
import styles from './ChartFrame.module.css';

interface Props {
  /** Names downloaded files, and is the suggested name when the chart is saved. */
  title: string;
  /** The studio the chart belongs to, so a saved chart reopens in it. */
  kind: ChartKind;
  /** Renders the chart at the measured width. */
  children: (width: number) => ReactNode;
  table: ReactNode;
  busy: boolean;
}

function DownloadIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path
        d="M12 4v11m0 0-4.5-4.5M12 15l4.5-4.5M5 19h14"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function LinkIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path
        d="M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
      />
    </svg>
  );
}

function SaveIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path
        d="M6 4h12v16l-6-4.5L6 20Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/**
 * Saves the chart as it is now (its studio and URL settings) to the signed-in
 * account. Signed out, it offers to sign in and come straight back.
 */
function SaveChart({
  kind,
  title,
  onMessage,
}: {
  kind: ChartKind;
  title: string;
  onMessage: (text: string) => void;
}) {
  const location = useLocation();
  const session = useSession();
  const save = useSaveChart();
  const [savedQuery, setSavedQuery] = useState<string | null>(null);
  const query = location.search.replace(/^\?/, '');

  if (session.isPending || session.isError) return null;
  if (!session.data) {
    const next = encodeURIComponent(`${location.pathname}${location.search}`);
    return (
      <Link className={styles.button} to={`/sign-in?next=${next}`}>
        <SaveIcon />
        Sign in to save
      </Link>
    );
  }
  return (
    <>
      <button
        type="button"
        className={styles.button}
        disabled={save.isPending}
        onClick={() =>
          save.mutate(
            { kind, title, query },
            {
              onSuccess: (chart) => {
                setSavedQuery(query);
                onMessage(`Saved “${chart.title}” to My charts.`);
              },
              onError: (error) => onMessage(`Could not save the chart. ${errorMessage(error)}`),
            },
          )
        }
      >
        <SaveIcon />
        Save to My charts
      </button>
      {savedQuery === query && (
        <Link className={styles.textLink} to="/my-charts">
          View My charts
        </Link>
      )}
    </>
  );
}

/**
 * Wraps a chart with its export actions and its data table. The chart's SVG is the
 * export: what you see is exactly what you download.
 */
export function ChartFrame({ title, kind, children, table, busy }: Props) {
  const [canvasRef, width] = useElementWidth<HTMLDivElement>();
  const [message, setMessage] = useState('');
  const [exporting, setExporting] = useState(false);
  const [showTable, setShowTable] = useState(false);
  const tableId = useId();
  const svgRef = useRef<SVGSVGElement | null>(null);

  const chartSvg = () => {
    svgRef.current = canvasRef.current?.querySelector('svg[data-chart]') ?? null;
    return svgRef.current;
  };

  const exportAs = async (format: 'png' | 'svg') => {
    const svg = chartSvg();
    if (!svg) return;
    setExporting(true);
    setMessage(format === 'png' ? 'Preparing image…' : 'Preparing SVG…');
    try {
      const text = serializeSvg(svg, await embeddedFontCss());
      const name = slugify(title);
      if (format === 'svg') {
        downloadBlob(new Blob([text], { type: 'image/svg+xml' }), `${name}.svg`);
      } else {
        const [, , w = '0', h = '0'] = (svg.getAttribute('viewBox') ?? '').split(' ');
        const scale = exportScale(Number(w));
        downloadBlob(await svgToPng(text, Number(w), Number(h), scale), `${name}.png`);
      }
      setMessage(`Downloaded ${name}.${format}.`);
    } catch (error) {
      setMessage(
        `Could not create the ${format.toUpperCase()}: ${error instanceof Error ? error.message : 'unknown error'}.`,
      );
    } finally {
      setExporting(false);
    }
  };

  const copyLink = async () => {
    try {
      await navigator.clipboard.writeText(window.location.href);
      setMessage('Link copied. Anyone with it sees this exact chart.');
    } catch {
      setMessage('Copying is blocked in this browser. Copy the address bar instead.');
    }
  };

  return (
    <div className={styles.frame}>
      <div ref={canvasRef} className={styles.canvas} aria-busy={busy}>
        {children(width)}
      </div>
      <div className={styles.actions}>
        <button
          type="button"
          className={styles.primary}
          disabled={exporting}
          onClick={() => void exportAs('png')}
        >
          <DownloadIcon />
          Download PNG
        </button>
        <button
          type="button"
          className={styles.button}
          disabled={exporting}
          onClick={() => void exportAs('svg')}
        >
          <DownloadIcon />
          Download SVG
        </button>
        <button type="button" className={styles.button} onClick={() => void copyLink()}>
          <LinkIcon />
          Copy link
        </button>
        <SaveChart kind={kind} title={title} onMessage={setMessage} />
      </div>
      <p className={styles.status} role="status">
        {message}
      </p>
      <button
        type="button"
        className={styles.tableToggle}
        aria-expanded={showTable}
        aria-controls={tableId}
        onClick={() => setShowTable((v) => !v)}
      >
        {showTable ? 'Hide data table' : 'Show data table'}
      </button>
      {/* Focusable so keyboard users can scroll a table wider than the screen. */}
      <div
        id={tableId}
        className={styles.tableRegion}
        hidden={!showTable}
        role="region"
        aria-label="Data table"
        tabIndex={0}
      >
        {showTable && table}
      </div>
    </div>
  );
}
