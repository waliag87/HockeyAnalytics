/**
 * The interaction layer every builder chart shares: hover and arrow-key reading of
 * marks, a tooltip, a spoken announcement, and optional click-to-highlight. Charts
 * supply marks in reading order with their centres in SVG coordinates; the layer
 * knows nothing about their geometry beyond that.
 */
import { Delaunay } from 'd3-delaunay';
import {
  useId,
  useMemo,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
} from 'react';
import styles from './Interactive.module.css';
import type { Box } from './labels';

export interface Mark {
  id: string;
  /** Centre of the mark, in SVG units, for the tooltip and nearest-point hover. */
  cx: number;
  cy: number;
  /** When given, hovering anywhere in the box selects the mark (bars, cells). */
  box?: Box;
  name: string;
  detail: string;
  rows: readonly { label: string; value: string }[];
}

interface Props {
  title: string;
  marks: readonly Mark[];
  width: number;
  height: number;
  /** Ids that are highlighted, for the announcement. */
  highlighted?: ReadonlySet<string> | undefined;
  onToggle?: ((id: string) => void) | undefined;
  /** Noun for the marks, in the instructions: "points", "bars", "cells". */
  noun: string;
  /** The SVG, drawn with the active mark (if any) so it can outline it. */
  children: (active: Mark | null) => ReactNode;
}

const inside = (b: Box, x: number, y: number) => x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1;

function describe(mark: Mark): string {
  const rows = mark.rows.map((r) => `${r.label} ${r.value}`).join('. ');
  return `${mark.name}${mark.detail ? `, ${mark.detail}` : ''}. ${rows}.`;
}

export function Interactive({
  title,
  marks,
  width,
  height,
  highlighted,
  onToggle,
  noun,
  children,
}: Props) {
  const instructionsId = useId();
  const [activeId, setActiveId] = useState<string | null>(null);
  const index = marks.findIndex((m) => m.id === activeId);
  const active = index >= 0 ? (marks[index] ?? null) : null;
  const hasBoxes = marks.some((m) => m.box);

  const delaunay = useMemo(
    () =>
      Delaunay.from(
        marks,
        (m) => m.cx,
        (m) => m.cy,
      ),
    [marks],
  );

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const svg = event.currentTarget.querySelector('svg');
    if (!svg || marks.length === 0) return;
    const rect = svg.getBoundingClientRect();
    const scale = width / rect.width;
    const px = (event.clientX - rect.left) * scale;
    const py = (event.clientY - rect.top) * scale;
    if (hasBoxes) {
      setActiveId(marks.find((m) => m.box && inside(m.box, px, py))?.id ?? null);
      return;
    }
    const m = marks[delaunay.find(px, py)];
    setActiveId(m && Math.hypot(m.cx - px, m.cy - py) < 40 ? m.id : null);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (marks.length === 0) return;
    const move = (to: number) => {
      event.preventDefault();
      setActiveId(marks[(to + marks.length) % marks.length]?.id ?? null);
    };
    switch (event.key) {
      case 'ArrowRight':
      case 'ArrowDown':
        move(index + 1);
        break;
      case 'ArrowLeft':
      case 'ArrowUp':
        move(index < 0 ? marks.length - 1 : index - 1);
        break;
      case 'Home':
        move(0);
        break;
      case 'End':
        move(marks.length - 1);
        break;
      case 'Enter':
      case ' ':
        if (active && onToggle) {
          event.preventDefault();
          onToggle(active.id);
        }
        break;
      case 'Escape':
        setActiveId(null);
        break;
    }
  };

  const left = active ? (active.cx / width) * 100 : 0;
  const top = active ? (active.cy / height) * 100 : 0;

  return (
    // A custom keyboard model (arrow keys between marks) needs role="application" so
    // screen readers pass the keys through; jsx-a11y does not count it as interactive.
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- see above
    <div
      className={styles.wrap}
      // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- see above
      tabIndex={0}
      role="application"
      aria-roledescription="interactive chart"
      aria-label={`${title}. Interactive ${noun}`}
      aria-describedby={instructionsId}
      onPointerMove={onPointerMove}
      onPointerLeave={() => setActiveId(null)}
      onClick={() => active && onToggle?.(active.id)}
      onKeyDown={onKeyDown}
      onBlur={() => setActiveId(null)}
    >
      {children(active)}
      {active && (
        <div
          className={styles.tooltip}
          aria-hidden="true"
          style={{
            left: `${left}%`,
            top: `${top}%`,
            transform: `translate(${left > 60 ? 'calc(-100% - 14px)' : '14px'}, ${top > 55 ? 'calc(-100% - 10px)' : '10px'})`,
          }}
        >
          <strong>{active.name}</strong>
          {active.detail}
          <dl>
            {active.rows.map((r) => (
              <div key={r.label} className={styles.pair}>
                <dt>{r.label}</dt>
                <dd>{r.value}</dd>
              </div>
            ))}
          </dl>
        </div>
      )}
      <p id={instructionsId} className={styles.hint}>
        {onToggle
          ? `Hover or use the arrow keys to read ${noun}. Click or press Enter to highlight one.`
          : `Hover or use the arrow keys to read ${noun}.`}
      </p>
      <p className="visually-hidden" role="status">
        {active ? `${describe(active)}${highlighted?.has(active.id) ? ' Highlighted.' : ''}` : ''}
      </p>
    </div>
  );
}
