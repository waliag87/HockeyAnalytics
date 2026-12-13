import { useId, useRef, useState, type ReactNode } from 'react';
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
  /** Used for download file names. */
  filename: string;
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

/**
 * Wraps a chart with its export actions and its data table. The chart's SVG is the
 * export: what you see is exactly what you download.
 */
export function ChartFrame({ filename, children, table, busy }: Props) {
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
      const name = slugify(filename);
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
