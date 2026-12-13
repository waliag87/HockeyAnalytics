import { Delaunay } from 'd3-delaunay';
import { scaleLinear } from 'd3-scale';
import { useId, useMemo, useState, type KeyboardEvent, type PointerEvent } from 'react';
import type { MetricDef, SourceAttribution } from '../api/types';
import { formatValue, ordinal } from '../lib/format';
import type { ChartTheme } from '../theme/chartTheme';
import { ChartSvg } from './ChartSvg';
import { axisTitle, isReversed, quadrantCaptions, scatterSummary } from './describe';
import { FOOTER_HEIGHT, headerLayout } from './header';
import { placeLabels, type Box, type LabelCandidate } from './labels';
import styles from './ScatterChart.module.css';
import { textWidth } from './text';

export interface ScatterPoint {
  id: string;
  /** Short label drawn on the chart (team code or surname). */
  label: string;
  /** Full name for tooltips and announcements. */
  name: string;
  detail: string;
  x: number;
  y: number;
  xPct: number | null;
  yPct: number | null;
}

interface Props {
  id: string;
  title: string;
  subtitles: readonly string[];
  points: readonly ScatterPoint[];
  xDef: MetricDef;
  yDef: MetricDef;
  xMedian: number | null;
  yMedian: number | null;
  highlight: ReadonlySet<string>;
  /** Label every point (teams) or only highlighted and extreme points (skaters). */
  labelAll: boolean;
  sources: readonly SourceAttribution[];
  width: number;
  theme: ChartTheme;
  onToggleHighlight?: (id: string) => void;
}

function describePoint(p: ScatterPoint, xDef: MetricDef, yDef: MetricDef): string {
  const pct = (v: number | null) => (v === null ? '' : `, ${ordinal(v)} percentile`);
  return `${p.name}, ${p.detail}. ${xDef.short_label} ${formatValue(p.x, xDef)}${pct(p.xPct)}. ${yDef.short_label} ${formatValue(p.y, yDef)}${pct(p.yPct)}.`;
}

export function ScatterChart(props: Props) {
  const {
    id,
    title,
    subtitles,
    points,
    xDef,
    yDef,
    xMedian,
    yMedian,
    highlight,
    labelAll,
    sources,
    width,
    theme,
    onToggleHighlight,
  } = props;
  const instructionsId = useId();
  const [active, setActive] = useState<number | null>(null);
  const narrow = width < 560;
  const header = headerLayout(width, title, subtitles);
  const pad = header.padding;

  const plotTop = header.height + 18;
  const plotHeight = Math.round(Math.max(300, Math.min(620, width * (narrow ? 0.95 : 0.56))));
  const plotLeft = pad + (narrow ? 44 : 58);
  const plotRight = width - pad - 6;
  const plotBottom = plotTop + plotHeight;
  const height = plotBottom + (narrow ? 62 : 58) + FOOTER_HEIGHT;

  const { x, y } = useMemo(() => {
    const extent = (values: number[]) => {
      const lo = Math.min(...values);
      const hi = Math.max(...values);
      const span = hi - lo || Math.abs(hi) || 1;
      return [lo - span * 0.06, hi + span * 0.06] as const;
    };
    const [x0, x1] = extent(points.map((p) => p.x));
    const [y0, y1] = extent(points.map((p) => p.y));
    const xs = scaleLinear()
      .domain(isReversed(xDef) ? [x1, x0] : [x0, x1])
      .range([plotLeft, plotRight])
      .nice();
    const ys = scaleLinear()
      .domain(isReversed(yDef) ? [y1, y0] : [y0, y1])
      .range([plotBottom, plotTop])
      .nice();
    return { x: xs, y: ys };
  }, [points, xDef, yDef, plotLeft, plotRight, plotTop, plotBottom]);

  // Keyboard order follows the x axis, left to right.
  const order = useMemo(
    () =>
      points
        .map((p, i) => [x(p.x), i] as const)
        .sort((a, b) => a[0] - b[0])
        .map(([, i]) => i),
    [points, x],
  );
  const delaunay = useMemo(
    () =>
      Delaunay.from(
        points,
        (p) => x(p.x),
        (p) => y(p.y),
      ),
    [points, x, y],
  );

  const radius = labelAll ? 6 : 4.5;
  const captions = useMemo(() => quadrantCaptions(xDef, yDef), [xDef, yDef]);
  const showCaptions = captions !== null && !narrow;

  // Fixed text inside the plot (quadrant captions, the median note) as boxes to avoid.
  const captionBoxes = useMemo((): Box[] => {
    const box = (
      text: string,
      left: number,
      baseline: number,
      anchor: 'start' | 'end',
      size: number,
      bold = 1,
    ): Box => {
      const w = textWidth(text, size) * bold;
      const x0 = anchor === 'start' ? left : left - w;
      return { x0: x0 - 2, y0: baseline - size, x1: x0 + w + 2, y1: baseline + 4 };
    };
    const boxes: Box[] = [];
    if (captions && showCaptions) {
      boxes.push(
        box(captions.topRight, plotRight - 10, plotTop + 20, 'end', 12, 1.08),
        box(captions.topLeft, plotLeft + 10, plotTop + 20, 'start', 12, 1.08),
        box(captions.bottomRight, plotRight - 10, plotBottom - 24, 'end', 12, 1.08),
        box(captions.bottomLeft, plotLeft + 10, plotBottom - 24, 'start', 12, 1.08),
      );
    }
    if (xMedian !== null)
      boxes.push(box('League median', x(xMedian) + 5, plotBottom - 8, 'start', 11));
    return boxes;
  }, [captions, showCaptions, plotLeft, plotRight, plotTop, plotBottom, xMedian, x]);

  const labels = useMemo(() => {
    const xm = xMedian ?? 0;
    const ym = yMedian ?? 0;
    const span = (domain: number[]) => Math.abs((domain[1] ?? 0) - (domain[0] ?? 0)) || 1;
    const xSpan = span(x.domain());
    const ySpan = span(y.domain());
    const extremeness = (p: ScatterPoint) => Math.hypot((p.x - xm) / xSpan, (p.y - ym) / ySpan);
    const ranked = [...points].sort((a, b) => {
      const ha = highlight.has(a.id) ? 1 : 0;
      const hb = highlight.has(b.id) ? 1 : 0;
      return hb - ha || extremeness(b) - extremeness(a);
    });
    const chosen = labelAll
      ? ranked
      : ranked.filter((p, i) => highlight.has(p.id) || i < (narrow ? 5 : 10));
    const candidates: LabelCandidate[] = chosen.map((p) => ({
      id: p.id,
      text: p.label,
      x: x(p.x),
      y: y(p.y),
    }));
    // Labels must not cover any point (its own included) or the fixed captions.
    const markers: Box[] = points.map((p) => {
      const r = (highlight.has(p.id) ? radius + 2 : radius) + 1;
      return { x0: x(p.x) - r, y0: y(p.y) - r, x1: x(p.x) + r, y1: y(p.y) + r };
    });
    return placeLabels(
      candidates,
      { x0: plotLeft, y0: plotTop, x1: plotRight, y1: plotBottom },
      12,
      {
        obstacles: [...markers, ...captionBoxes],
      },
    );
  }, [
    points,
    highlight,
    labelAll,
    narrow,
    x,
    y,
    xMedian,
    yMedian,
    plotLeft,
    plotRight,
    plotTop,
    plotBottom,
    radius,
    captionBoxes,
  ]);

  const xTicks = x.ticks(narrow ? 4 : 7);
  const yTicks = y.ticks(narrow ? 5 : 6);
  const tickDef = (def: MetricDef) => ({
    ...def,
    precision: Math.min(def.precision, def.unit === 'percent' ? 0 : 2),
  });
  const activePoint = active === null ? null : points[active];

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const svg = event.currentTarget.querySelector('svg');
    if (!svg || points.length === 0) return;
    const rect = svg.getBoundingClientRect();
    const scale = width / rect.width;
    const px = (event.clientX - rect.left) * scale;
    const py = (event.clientY - rect.top) * scale;
    const index = delaunay.find(px, py);
    const p = points[index];
    setActive(p && Math.hypot(x(p.x) - px, y(p.y) - py) < 40 ? index : null);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (points.length === 0) return;
    const position = active === null ? -1 : order.indexOf(active);
    const move = (to: number) => {
      event.preventDefault();
      setActive(order[(to + order.length) % order.length] ?? null);
    };
    switch (event.key) {
      case 'ArrowRight':
      case 'ArrowDown':
        move(position + 1);
        break;
      case 'ArrowLeft':
      case 'ArrowUp':
        move(position < 0 ? order.length - 1 : position - 1);
        break;
      case 'Home':
        move(0);
        break;
      case 'End':
        move(order.length - 1);
        break;
      case 'Enter':
      case ' ':
        if (activePoint && onToggleHighlight) {
          event.preventDefault();
          onToggleHighlight(activePoint.id);
        }
        break;
      case 'Escape':
        setActive(null);
        break;
    }
  };

  const tooltipLeft = activePoint ? (x(activePoint.x) / width) * 100 : 0;
  const tooltipTop = activePoint ? (y(activePoint.y) / height) * 100 : 0;
  const pct = (v: number | null) => (v === null ? '' : ` (${ordinal(v)})`);

  return (
    // A custom keyboard model (arrow keys between points) needs role="application" so
    // screen readers pass the keys through; jsx-a11y does not count it as interactive.
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- see above
    <div
      className={styles.wrap}
      // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- see above
      tabIndex={0}
      role="application"
      aria-roledescription="interactive chart"
      aria-label={`${title}. Interactive points`}
      aria-describedby={instructionsId}
      onPointerMove={onPointerMove}
      onPointerLeave={() => setActive(null)}
      onClick={() => activePoint && onToggleHighlight?.(activePoint.id)}
      onKeyDown={onKeyDown}
      onBlur={() => setActive(null)}
    >
      <ChartSvg
        id={id}
        width={width}
        height={height}
        header={header}
        title={title}
        summary={scatterSummary(points, xDef, yDef)}
        sources={sources}
        theme={theme}
      >
        <g aria-hidden="true">
          {xTicks.map((t) => (
            <g key={`x${t}`}>
              <line x1={x(t)} x2={x(t)} y1={plotTop} y2={plotBottom} stroke={theme.grid} />
              <text
                x={x(t)}
                y={plotBottom + 20}
                fontSize={12}
                fill={theme.ink2}
                textAnchor="middle"
              >
                {formatValue(t, tickDef(xDef))}
              </text>
            </g>
          ))}
          {yTicks.map((t) => (
            <g key={`y${t}`}>
              <line x1={plotLeft} x2={plotRight} y1={y(t)} y2={y(t)} stroke={theme.grid} />
              <text x={plotLeft - 8} y={y(t) + 4} fontSize={12} fill={theme.ink2} textAnchor="end">
                {formatValue(t, tickDef(yDef))}
              </text>
            </g>
          ))}
          <rect
            x={plotLeft}
            y={plotTop}
            width={plotRight - plotLeft}
            height={plotHeight}
            fill="none"
            stroke={theme.axis}
          />
          <text
            x={(plotLeft + plotRight) / 2}
            y={plotBottom + 44}
            fontSize={13}
            fontWeight={700}
            fill={theme.ink}
            textAnchor="middle"
          >
            {axisTitle(xDef, 'x')}
          </text>
          <text
            transform={`translate(${pad + 10} ${(plotTop + plotBottom) / 2}) rotate(-90)`}
            fontSize={13}
            fontWeight={700}
            fill={theme.ink}
            textAnchor="middle"
          >
            {narrow
              ? `${yDef.short_label}${isReversed(yDef) ? ', reversed' : ''}`
              : axisTitle(yDef, 'y')}
          </text>

          {xMedian !== null && (
            <line
              x1={x(xMedian)}
              x2={x(xMedian)}
              y1={plotTop}
              y2={plotBottom}
              stroke={theme.ink2}
              strokeOpacity={0.55}
              strokeDasharray="5 4"
            />
          )}
          {yMedian !== null && (
            <line
              x1={plotLeft}
              x2={plotRight}
              y1={y(yMedian)}
              y2={y(yMedian)}
              stroke={theme.ink2}
              strokeOpacity={0.55}
              strokeDasharray="5 4"
            />
          )}
          {xMedian !== null && (
            <text x={x(xMedian) + 5} y={plotBottom - 8} fontSize={11} fill={theme.ink2}>
              League median
            </text>
          )}

          {captions && showCaptions && (
            <g
              fontSize={12}
              fontWeight={700}
              fill={theme.ink2}
              paintOrder="stroke"
              stroke={theme.surface}
              strokeWidth={3}
              strokeLinejoin="round"
            >
              <text x={plotRight - 10} y={plotTop + 20} textAnchor="end">
                {captions.topRight}
              </text>
              <text x={plotLeft + 10} y={plotTop + 20}>
                {captions.topLeft}
              </text>
              <text x={plotRight - 10} y={plotBottom - 24} textAnchor="end">
                {captions.bottomRight}
              </text>
              <text x={plotLeft + 10} y={plotBottom - 24}>
                {captions.bottomLeft}
              </text>
            </g>
          )}

          {points
            .filter((p) => !highlight.has(p.id))
            .map((p) => (
              <circle
                key={p.id}
                cx={x(p.x)}
                cy={y(p.y)}
                r={radius}
                fill={theme.point}
                stroke={theme.surface}
                strokeWidth={1.5}
              />
            ))}
          {points
            .filter((p) => highlight.has(p.id))
            .map((p) => (
              <circle
                key={p.id}
                cx={x(p.x)}
                cy={y(p.y)}
                r={radius + 2}
                fill={theme.highlight}
                stroke={theme.surface}
                strokeWidth={2}
              />
            ))}
          {labels.map((l) => (
            <text
              key={l.id}
              x={l.x}
              y={l.y}
              fontSize={12}
              fontWeight={highlight.has(l.id) ? 700 : 400}
              fill={highlight.has(l.id) ? theme.highlight : theme.ink}
              textAnchor={l.anchor}
              paintOrder="stroke"
              stroke={theme.surface}
              strokeWidth={3}
              strokeLinejoin="round"
            >
              {l.text}
            </text>
          ))}
          {activePoint && (
            <circle
              data-export="exclude"
              cx={x(activePoint.x)}
              cy={y(activePoint.y)}
              r={radius + 6}
              fill="none"
              stroke={theme.ink}
              strokeWidth={2}
            />
          )}
        </g>
      </ChartSvg>

      {activePoint && (
        <div
          className={styles.tooltip}
          aria-hidden="true"
          style={{
            left: `${tooltipLeft}%`,
            top: `${tooltipTop}%`,
            transform: `translate(${tooltipLeft > 60 ? 'calc(-100% - 14px)' : '14px'}, ${tooltipTop > 55 ? 'calc(-100% - 10px)' : '10px'})`,
          }}
        >
          <strong>{activePoint.name}</strong>
          {activePoint.detail}
          <dl>
            <dt>{xDef.short_label}</dt>
            <dd>
              {formatValue(activePoint.x, xDef)}
              {pct(activePoint.xPct)}
            </dd>
            <dt>{yDef.short_label}</dt>
            <dd>
              {formatValue(activePoint.y, yDef)}
              {pct(activePoint.yPct)}
            </dd>
          </dl>
        </div>
      )}
      <p id={instructionsId} className={styles.hint}>
        {onToggleHighlight
          ? 'Hover or use the arrow keys to read points. Click or press Enter to highlight one.'
          : 'Hover or use the arrow keys to read points.'}
      </p>
      <p className="visually-hidden" role="status">
        {activePoint
          ? `${describePoint(activePoint, xDef, yDef)}${highlight.has(activePoint.id) ? ' Highlighted.' : ''}`
          : ''}
      </p>
    </div>
  );
}
