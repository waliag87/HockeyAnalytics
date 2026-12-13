import {
  useId,
  useRef,
  useState,
  type CSSProperties,
  type FocusEvent,
  type KeyboardEvent,
  type ReactNode,
} from 'react';
import { flushSync } from 'react-dom';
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
  tableToCsv,
} from '../../lib/exportChart';
import styles from './ChartFrame.module.css';

interface Props {
  /** Names downloaded files, and is the suggested name when the chart is saved. */
  title: string;
  /** The tool the chart belongs to, so a saved chart reopens in it. */
  kind: ChartKind;
  /** Renders the chart at the layout width. */
  children: (width: number) => ReactNode;
  table: ReactNode;
  busy: boolean;
  /**
   * A fixed layout width (an artboard): the chart is laid out at this width and
   * scaled to fit, so the preview is exactly the export. Omit to fit the screen.
   */
  layoutWidth?: number | undefined;
  /** The artboard's layout height, when it has one, so the preview fits the screen. */
  layoutHeight?: number | undefined;
  /** A line under the artboard, such as its size and download dimensions. */
  caption?: string | undefined;
  /** PNG width in pixels. Defaults to at least 1600. */
  exportWidth?: number | undefined;
  /** Extra controls for the toolbar, such as the artboard size. */
  tools?: ReactNode;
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

function CheckIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path
        d="m5 12.5 4.5 4.5L19 7.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.25"
        strokeLinecap="round"
        strokeLinejoin="round"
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
  onMessage: (text: string, linkToCharts?: boolean) => void;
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
        <span className={styles.label}>Sign in to save</span>
      </Link>
    );
  }
  // Saving the same settings again updates the saved chart rather than adding one.
  const saved = savedQuery === query;
  return (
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
              onMessage(`Saved “${chart.title}” to My charts.`, true);
            },
            onError: (error) => onMessage(`Could not save the chart. ${errorMessage(error)}`),
          },
        )
      }
    >
      {saved ? <CheckIcon /> : <SaveIcon />}
      <span className={styles.label}>{saved ? 'Saved' : 'Save'}</span>
    </button>
  );
}

type Tab = 'chart' | 'data';

/**
 * Wraps a chart with its toolbar (chart and data tabs, save, share, download) and its
 * data table. The chart's SVG is the export: what you see is exactly what you download.
 */
export function ChartFrame({
  title,
  kind,
  children,
  table,
  busy,
  layoutWidth,
  layoutHeight,
  caption,
  exportWidth,
  tools,
}: Props) {
  const [canvasRef, measured] = useElementWidth<HTMLDivElement>();
  // A fixed artboard much wider than the screen would shrink to unreadable type, so
  // small screens preview at their own width; exports still use the artboard layout,
  // drawn off screen for the moment of the export.
  const fitted = layoutWidth !== undefined && measured < layoutWidth * 0.7;
  const width = fitted ? measured : (layoutWidth ?? measured);
  const onMat = layoutWidth !== undefined && !fitted;
  const [exportLayout, setExportLayout] = useState(false);
  const exportRef = useRef<HTMLDivElement>(null);
  const [message, setMessage] = useState('');
  const [messageLink, setMessageLink] = useState(false);
  const [copied, setCopied] = useState(false);
  const say = (text: string, linkToCharts = false) => {
    setMessage(text);
    setMessageLink(linkToCharts);
  };
  const [exporting, setExporting] = useState(false);
  const [tab, setTab] = useState<Tab>('chart');
  const [menuOpen, setMenuOpen] = useState(false);
  const id = useId();
  const tableRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const tabRefs = useRef<Record<Tab, HTMLButtonElement | null>>({ chart: null, data: null });

  const chartSvg = (): SVGSVGElement | null => {
    if (!fitted) return canvasRef.current?.querySelector<SVGSVGElement>('svg[data-chart]') ?? null;
    flushSync(() => setExportLayout(true));
    return exportRef.current?.querySelector<SVGSVGElement>('svg[data-chart]') ?? null;
  };

  const exportAs = async (format: 'png' | 'svg' | 'csv') => {
    setMenuOpen(false);
    const name = slugify(title);
    if (format === 'csv') {
      const element = tableRef.current?.querySelector('table');
      if (!element) return;
      downloadBlob(new Blob([tableToCsv(element)], { type: 'text/csv' }), `${name}.csv`);
      say(`Downloaded ${name}.csv.`);
      return;
    }
    const svg = chartSvg();
    if (!svg) return;
    setExporting(true);
    say(format === 'png' ? 'Preparing image…' : 'Preparing SVG…');
    try {
      const text = serializeSvg(svg, await embeddedFontCss());
      if (format === 'svg') {
        downloadBlob(new Blob([text], { type: 'image/svg+xml' }), `${name}.svg`);
        say(`Downloaded ${name}.svg.`);
      } else {
        const [, , w = '0', h = '0'] = (svg.getAttribute('viewBox') ?? '').split(' ');
        const scale = exportWidth ? exportWidth / Number(w) : exportScale(Number(w));
        const px = `${Math.round(Number(w) * scale)}x${Math.round(Number(h) * scale)}`;
        downloadBlob(await svgToPng(text, Number(w), Number(h), scale), `${name}-${px}.png`);
        say(`Downloaded ${name}-${px}.png.`);
      }
    } catch (error) {
      say(
        `Could not create the ${format.toUpperCase()}: ${error instanceof Error ? error.message : 'unknown error'}.`,
      );
    } finally {
      setExporting(false);
      setExportLayout(false);
    }
  };

  const copyLink = async () => {
    try {
      await navigator.clipboard.writeText(window.location.href);
      say('Link copied. Anyone with it sees this exact chart.');
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      say('Copying is blocked in this browser. Copy the address bar instead.');
    }
  };

  const onTabKey = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const next: Tab =
      event.key === 'Home'
        ? 'chart'
        : event.key === 'End'
          ? 'data'
          : tab === 'chart'
            ? 'data'
            : 'chart';
    setTab(next);
    tabRefs.current[next]?.focus();
  };

  // Escape closes the download menu and returns focus to its button; so does
  // tabbing out of it.
  const menuItem = {
    onKeyDown: (event: KeyboardEvent<HTMLButtonElement>) => {
      if (event.key === 'Escape' && menuOpen) {
        setMenuOpen(false);
        menuRef.current?.querySelector('button')?.focus();
      }
    },
    onBlur: (event: FocusEvent<HTMLButtonElement>) => {
      if (!menuRef.current?.contains(event.relatedTarget)) setMenuOpen(false);
    },
  };

  const tabButton = (value: Tab, label: string) => (
    <button
      ref={(el) => {
        tabRefs.current[value] = el;
      }}
      type="button"
      role="tab"
      id={`${id}-${value}-tab`}
      aria-selected={tab === value}
      aria-controls={`${id}-${value}`}
      tabIndex={tab === value ? 0 : -1}
      className={styles.tab}
      onClick={() => setTab(value)}
      onKeyDown={onTabKey}
    >
      {label}
    </button>
  );

  return (
    <div className={styles.frame}>
      <div className={styles.toolbar}>
        <div role="tablist" aria-label="View" className={styles.tabs}>
          {tabButton('chart', 'Chart')}
          {tabButton('data', 'Data')}
        </div>
        {tools && <div className={styles.tools}>{tools}</div>}
        <div className={styles.actions}>
          <SaveChart kind={kind} title={title} onMessage={say} />
          <button type="button" className={styles.button} onClick={() => void copyLink()}>
            {copied ? <CheckIcon /> : <LinkIcon />}
            <span className={styles.label}>{copied ? 'Copied' : 'Copy link'}</span>
          </button>
          {/* A disclosure, not an ARIA menu: Tab moves through its three buttons. */}
          <div ref={menuRef} className={styles.menu}>
            <button
              type="button"
              className={styles.primary}
              aria-expanded={menuOpen}
              aria-controls={`${id}-downloads`}
              disabled={exporting}
              onClick={() => setMenuOpen((open) => !open)}
              {...menuItem}
            >
              <DownloadIcon />
              <span className={styles.label}>Download</span>
            </button>
            <ul id={`${id}-downloads`} className={styles.menuList} hidden={!menuOpen}>
              <li>
                <button type="button" onClick={() => void exportAs('png')} {...menuItem}>
                  PNG image
                  <span>
                    {exportWidth ? `${exportWidth} pixels wide, at this size` : 'High resolution'}
                  </span>
                </button>
              </li>
              <li>
                <button type="button" onClick={() => void exportAs('svg')} {...menuItem}>
                  SVG vector
                  <span>For print and editing</span>
                </button>
              </li>
              <li>
                <button type="button" onClick={() => void exportAs('csv')} {...menuItem}>
                  CSV data
                  <span>The rows behind the chart</span>
                </button>
              </li>
            </ul>
          </div>
        </div>
      </div>
      <div
        id={`${id}-chart`}
        role="tabpanel"
        aria-labelledby={`${id}-chart-tab`}
        hidden={tab !== 'chart'}
      >
        <div
          ref={canvasRef}
          className={onMat ? `${styles.canvas} ${styles.mat}` : styles.canvas}
          aria-busy={busy}
        >
          {busy && <div className={styles.progress} aria-hidden="true" />}
          {width > 0 &&
            (onMat ? (
              // The artboard keeps its proportions and scales to fit the screen, so the
              // whole chart is in view while it is edited.
              <div
                className={styles.artboard}
                data-fixed-height={layoutHeight ? '' : undefined}
                style={
                  {
                    '--art-w': `${String(layoutWidth)}px`,
                    '--art-ratio': layoutHeight ? layoutHeight / layoutWidth : 1,
                  } as CSSProperties
                }
              >
                {children(width)}
              </div>
            ) : (
              children(width)
            ))}
        </div>
        {fitted ? (
          <p className={styles.fitNote}>
            Fitted to your screen. Downloads use the full {layoutWidth * 2}-pixel layout.
          </p>
        ) : (
          caption && <p className={styles.fitNote}>{caption}</p>
        )}
        {exportLayout && layoutWidth !== undefined && (
          <div ref={exportRef} className={styles.offscreen} aria-hidden="true">
            {children(layoutWidth)}
          </div>
        )}
      </div>
      {/* Focusable so keyboard users can scroll a table wider than the screen. */}
      <div
        id={`${id}-data`}
        ref={tableRef}
        role="tabpanel"
        aria-labelledby={`${id}-data-tab`}
        hidden={tab !== 'data'}
        className={styles.tableRegion}
        tabIndex={0}
      >
        {table}
      </div>
      {/* A toast by the corner of the screen, next to where people look after acting. */}
      <div className={styles.toast} role="status" data-empty={message ? undefined : ''}>
        {message && (
          <>
            <span>{message}</span>
            {messageLink && (
              <Link className={styles.toastLink} to="/my-charts">
                View My charts
              </Link>
            )}
            <button
              type="button"
              className={styles.toastClose}
              aria-label="Dismiss"
              onClick={() => say('')}
            >
              ×
            </button>
          </>
        )}
      </div>
    </div>
  );
}
