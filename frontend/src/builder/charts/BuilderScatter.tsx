import { scaleLinear, scaleSqrt } from 'd3-scale';
import { useMemo, type ReactNode } from 'react';
import type { Position } from '../../api/types';
import { ChartSvg } from '../../charts/ChartSvg';
import { axisTitle, isReversed, quadrantCaptions } from '../../charts/describe';
import { headerLayout, wantsCompactHeader } from '../../charts/header';
import { Interactive, type Mark } from '../../charts/Interactive';
import { placeLabels, type Box, type LabelCandidate } from '../../charts/labels';
import { Marker } from '../../charts/markers';
import { SHAPES } from '../../charts/shapes';
import { textWidth } from '../../charts/text';
import { percentileScale } from '../../lib/color';
import { formatValue } from '../../lib/format';
import type { Entry } from '../data';
import type { ResolvedMetric } from '../formula';
import type { ColorBy } from '../spec';
import {
  clipSegment,
  formatTick,
  leastSquares,
  paddedNonNegative,
  rowsFor,
  type ChartBase,
} from './common';
import { POSITION_LABEL, POSITION_ORDER, scatterSummary } from './model';

interface Props extends ChartBase {
  entries: readonly Entry[];
  x: ResolvedMetric;
  y: ResolvedMetric;
  size: ResolvedMetric | null;
  colorBy: ColorBy;
  color: ResolvedMetric | null;
  fit: boolean;
  medians: Record<string, number | null>;
  /** Label every point (teams) or only highlighted and extreme points (skaters). */
  labelAll: boolean;
}

interface Point {
  entry: Entry;
  x: number;
  y: number;
  r: number;
  fill: string;
  shape: (typeof SHAPES)[number];
}

export function BuilderScatter(props: Props) {
  const { id, title, subtitles, sources, width, theme, highlight, paint, onToggle } = props;
  const { entries, x: xSlot, y: ySlot, size, colorBy, color, fit, medians, labelAll } = props;
  const narrow = width < 560;
  const header = headerLayout(width, title, subtitles, {
    compact: wantsCompactHeader(width, props.height),
  });
  const pad = header.padding;
  const xDef = xSlot.def;
  const yDef = ySlot.def;

  const legendTop = header.height + 6;
  const presentPositions = useMemo(
    () => POSITION_ORDER.filter((p) => entries.some((e) => e.position === p)),
    [entries],
  );
  const sizeRange: [number, number] | null = size ? (labelAll ? [3, 16] : [2, 12]) : null;
  const legend = flow(
    legendItems({
      theme,
      positions: colorBy === 'position' ? presentPositions : [],
      color: colorBy === 'metric' ? color : null,
      size,
      sizeRange,
      divergent: percentileScale(theme.diverging),
    }),
    pad,
    legendTop + 18,
    width - pad * 2,
  );
  // The y-axis title sits horizontally above the plot, so it never overprints ticks.
  const plotTop = header.height + 18 + legend.rows * 26 + 22;
  const below = narrow ? 52 : 50;
  const plotHeight = props.height
    ? Math.max(120, props.height - plotTop - below - header.footer)
    : Math.round(Math.max(300, Math.min(620, width * (narrow ? 0.95 : 0.56))));
  const plotLeft = pad + (narrow ? 40 : 50);
  const plotRight = width - pad - 6;
  const plotBottom = plotTop + plotHeight;
  const height = plotBottom + below + header.footer;
  const plotBox = { x0: plotLeft, y0: plotTop, x1: plotRight, y1: plotBottom };

  const valid = useMemo(
    () =>
      entries.filter((e) => {
        const vx = e.values[xSlot.id];
        const vy = e.values[ySlot.id];
        return vx !== null && vx !== undefined && vy !== null && vy !== undefined;
      }),
    [entries, xSlot.id, ySlot.id],
  );

  const { xs, ys } = useMemo(() => {
    const [x0, x1] = paddedNonNegative(valid.map((e) => e.values[xSlot.id] ?? 0));
    const [y0, y1] = paddedNonNegative(valid.map((e) => e.values[ySlot.id] ?? 0));
    return {
      xs: scaleLinear()
        .domain(isReversed(xDef) ? [x1, x0] : [x0, x1])
        .range([plotLeft, plotRight])
        .nice(),
      ys: scaleLinear()
        .domain(isReversed(yDef) ? [y1, y0] : [y0, y1])
        .range([plotBottom, plotTop])
        .nice(),
    };
  }, [valid, xSlot.id, ySlot.id, xDef, yDef, plotLeft, plotRight, plotTop, plotBottom]);

  // Teams are few and all labelled; skaters are many, so the crowd recedes as context.
  const base = labelAll ? 6 : 3.4;
  const sizeScale = useMemo(() => {
    if (!size) return null;
    const vs = valid.map((e) => e.values[size.id]).filter((v): v is number => v != null);
    const lo = Math.min(...vs);
    const hi = Math.max(...vs);
    // Area, not radius, follows the value, measured from the smallest value shown.
    return scaleSqrt()
      .domain([0, hi - lo || 1])
      .range(labelAll ? [3, 13] : [2.5, 9])
      .clamp(true);
  }, [size, valid, labelAll]);
  const sizeMin = useMemo(() => {
    if (!size) return 0;
    return Math.min(...valid.map((e) => e.values[size.id] ?? Infinity));
  }, [size, valid]);

  const divergent = useMemo(() => percentileScale(theme.diverging), [theme.diverging]);

  const points: Point[] = useMemo(
    () =>
      valid
        .map((entry) => {
          const sv = size ? entry.values[size.id] : null;
          const r = sizeScale && sv != null ? Math.max(2, sizeScale(sv - sizeMin)) : base;
          const slot = entry.position ? POSITION_ORDER.indexOf(entry.position) : -1;
          const pct = color ? entry.percentiles[color.id] : null;
          const fill =
            colorBy === 'position' && slot >= 0
              ? (theme.series[slot] ?? theme.point)
              : colorBy === 'metric' && pct != null
                ? divergent(pct)
                : colorBy === 'none' && paint.has(entry.id)
                  ? (paint.get(entry.id) ?? theme.highlight)
                  : theme.point;
          return {
            entry,
            x: xs(entry.values[xSlot.id] ?? 0),
            y: ys(entry.values[ySlot.id] ?? 0),
            r,
            fill,
            shape: colorBy === 'position' && slot >= 0 ? (SHAPES[slot] ?? 'circle') : 'circle',
          };
        })
        // Big marks first, so small ones stay visible on top; highlights last of all.
        .sort(
          (a, b) =>
            Number(highlight.has(a.entry.id)) - Number(highlight.has(b.entry.id)) || b.r - a.r,
        ),
    [
      valid,
      size,
      sizeScale,
      sizeMin,
      base,
      color,
      colorBy,
      theme,
      divergent,
      highlight,
      paint,
      xs,
      ys,
      xSlot.id,
      ySlot.id,
    ],
  );

  const line = useMemo(() => {
    if (!fit) return null;
    const f = leastSquares(
      valid.map((e) => ({ x: e.values[xSlot.id] ?? 0, y: e.values[ySlot.id] ?? 0 })),
    );
    if (!f) return null;
    const [d0, d1] = xs.domain() as [number, number];
    const a = { x: xs(d0), y: ys(f.intercept + f.slope * d0) };
    const b = { x: xs(d1), y: ys(f.intercept + f.slope * d1) };
    const clipped = clipSegment(a, b, plotBox);
    if (!clipped) return null;
    const [start, end] = clipped;
    const text = `Line of best fit, r = ${f.r.toFixed(2)}`;
    return {
      fit: f,
      a: start,
      b: end,
      label: { text, x: end.x - 4, y: end.y + (end.y < plotTop + 20 ? 16 : -8) },
    };
    // plotBox is derived from the four plot edges listed here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fit, valid, xSlot.id, ySlot.id, xs, ys, plotLeft, plotRight, plotTop, plotBottom]);

  // Quadrant captions sit in the corners; any that would cover a point is dropped.
  const captions = useMemo(() => {
    const words = quadrantCaptions(xDef, yDef);
    if (!words || narrow || colorBy !== 'none') return [];
    const w = (t: string) => textWidth(t, 12) * 1.08;
    const all = [
      { text: words.topRight, x: plotRight - 10, y: plotTop + 20, anchor: 'end' as const },
      { text: words.topLeft, x: plotLeft + 10, y: plotTop + 20, anchor: 'start' as const },
      { text: words.bottomRight, x: plotRight - 10, y: plotBottom - 12, anchor: 'end' as const },
      { text: words.bottomLeft, x: plotLeft + 10, y: plotBottom - 12, anchor: 'start' as const },
    ].map((c) => ({
      ...c,
      box: {
        x0: c.anchor === 'end' ? c.x - w(c.text) - 2 : c.x - 2,
        y0: c.y - 14,
        x1: c.anchor === 'end' ? c.x + 2 : c.x + w(c.text) + 2,
        y1: c.y + 4,
      },
    }));
    return all.filter(
      (c) =>
        !valid.some((e) => {
          const px = xs(e.values[xSlot.id] ?? 0);
          const py = ys(e.values[ySlot.id] ?? 0);
          return px > c.box.x0 - 4 && px < c.box.x1 + 4 && py > c.box.y0 - 4 && py < c.box.y1 + 4;
        }),
    );
  }, [
    xDef,
    yDef,
    narrow,
    colorBy,
    plotLeft,
    plotRight,
    plotTop,
    plotBottom,
    valid,
    xs,
    ys,
    xSlot.id,
    ySlot.id,
  ]);
  const xMedian = medians[xSlot.id] ?? null;
  const yMedian = medians[ySlot.id] ?? null;

  const labels = useMemo(() => {
    const span = (d: number[]) => Math.abs((d[1] ?? 0) - (d[0] ?? 0)) || 1;
    const xSpan = span(xs.domain());
    const ySpan = span(ys.domain());
    const xm = xMedian ?? 0;
    const ym = yMedian ?? 0;
    const extreme = (e: Entry) =>
      Math.hypot(
        ((e.values[xSlot.id] ?? 0) - xm) / xSpan,
        ((e.values[ySlot.id] ?? 0) - ym) / ySpan,
      );
    const ranked = [...valid].sort(
      (a, b) =>
        Number(highlight.has(b.id)) - Number(highlight.has(a.id)) || extreme(b) - extreme(a),
    );
    const chosen = labelAll
      ? ranked
      : ranked.filter((e, i) => highlight.has(e.id) || i < (narrow ? 5 : 10));
    const candidates: LabelCandidate[] = chosen.map((e) => ({
      id: e.id,
      text: e.label,
      x: xs(e.values[xSlot.id] ?? 0),
      y: ys(e.values[ySlot.id] ?? 0),
    }));
    const obstacles: Box[] = points.map((p) => ({
      x0: p.x - p.r - 1,
      y0: p.y - p.r - 1,
      x1: p.x + p.r + 1,
      y1: p.y + p.r + 1,
    }));
    obstacles.push(...captions.map((c) => c.box));
    // Rule and fit-line labels are fixed; point labels go around them.
    const textBox = (x: number, y: number, text: string, size: number, anchor: 'start' | 'end') => {
      const w = textWidth(text, size);
      const x0 = anchor === 'start' ? x : x - w;
      return { x0: x0 - 2, y0: y - size, x1: x0 + w + 2, y1: y + 3 };
    };
    if (xMedian !== null)
      obstacles.push(
        textBox(xs(xMedian) + 4, plotTop + 10, `Median ${formatValue(xMedian, xDef)}`, 11, 'start'),
      );
    if (yMedian !== null)
      obstacles.push(
        textBox(plotRight - 4, ys(yMedian) - 5, `Median ${formatValue(yMedian, yDef)}`, 11, 'end'),
      );
    if (line) obstacles.push(textBox(line.label.x, line.label.y, line.label.text, 12, 'end'));
    return placeLabels(candidates, plotBox, 12, { obstacles, leaders: true });
    // plotBox is derived from the four plot edges listed here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    valid,
    points,
    highlight,
    labelAll,
    narrow,
    xs,
    ys,
    xMedian,
    yMedian,
    xSlot.id,
    ySlot.id,
    captions,
    line,
    xDef,
    yDef,
    plotLeft,
    plotRight,
    plotTop,
    plotBottom,
  ]);

  const slots = [xSlot, ySlot, size, color].filter(
    (s, i, all): s is ResolvedMetric => s !== null && all.findIndex((o) => o?.id === s.id) === i,
  );
  const marks: Mark[] = useMemo(
    () =>
      [...points]
        .sort((a, b) => a.x - b.x)
        .map((p) => ({
          id: p.entry.id,
          cx: p.x,
          cy: p.y,
          name: p.entry.name,
          detail: p.entry.detail,
          rows: rowsFor(p.entry, slots),
        })),
    // slots are derived from the four slot props.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [points, xSlot, ySlot, size, color],
  );

  const xTicks = xs.ticks(narrow ? 4 : 7);
  const yTicks = ys.ticks(narrow ? 5 : 6);

  return (
    <Interactive
      title={title}
      marks={marks}
      width={width}
      height={height}
      highlighted={highlight}
      onToggle={onToggle}
      noun="points"
    >
      {(active) => (
        <ChartSvg
          id={id}
          width={width}
          height={height}
          header={header}
          title={title}
          summary={scatterSummary(valid, xSlot, ySlot, line?.fit ?? null)}
          sources={sources}
          theme={theme}
        >
          <g aria-hidden="true">
            {legend.nodes}
            {xTicks.map((t) => (
              <g key={`x${t}`}>
                <line x1={xs(t)} x2={xs(t)} y1={plotTop} y2={plotBottom} stroke={theme.grid} />
                <text
                  x={xs(t)}
                  y={plotBottom + 20}
                  fontSize={12}
                  fill={theme.ink2}
                  textAnchor="middle"
                >
                  {formatTick(t, xTicks, xDef)}
                </text>
              </g>
            ))}
            {yTicks.map((t) => (
              <g key={`y${t}`}>
                <line x1={plotLeft} x2={plotRight} y1={ys(t)} y2={ys(t)} stroke={theme.grid} />
                <text
                  x={plotLeft - 8}
                  y={ys(t) + 4}
                  fontSize={12}
                  fill={theme.ink2}
                  textAnchor="end"
                >
                  {formatTick(t, yTicks, yDef)}
                </text>
              </g>
            ))}
            <line
              x1={plotLeft}
              x2={plotRight}
              y1={plotBottom}
              y2={plotBottom}
              stroke={theme.axis}
            />
            <text
              x={plotRight}
              y={plotBottom + 40}
              fontSize={13}
              fontWeight={700}
              fill={theme.ink}
              textAnchor="end"
            >
              {narrow ? `${xDef.short_label} →` : `${axisTitle(xDef, 'x')} →`}
            </text>
            <text x={pad} y={plotTop - 12} fontSize={13} fontWeight={700} fill={theme.ink}>
              {narrow
                ? `↑ ${yDef.short_label}${isReversed(yDef) ? ', reversed' : ''}`
                : `↑ ${axisTitle(yDef, 'y')}`}
            </text>
            {xMedian !== null && (
              <g>
                <line
                  x1={xs(xMedian)}
                  x2={xs(xMedian)}
                  y1={plotTop}
                  y2={plotBottom}
                  stroke={theme.ink2}
                  strokeOpacity={0.7}
                  strokeDasharray="4 4"
                />
                <text
                  x={xs(xMedian) + 4}
                  y={plotTop + 10}
                  fontSize={11}
                  fill={theme.ink2}
                  paintOrder="stroke"
                  stroke={theme.surface}
                  strokeWidth={3}
                >
                  {`Median ${formatValue(xMedian, xDef)}`}
                </text>
              </g>
            )}
            {yMedian !== null && (
              <g>
                <line
                  x1={plotLeft}
                  x2={plotRight}
                  y1={ys(yMedian)}
                  y2={ys(yMedian)}
                  stroke={theme.ink2}
                  strokeOpacity={0.7}
                  strokeDasharray="4 4"
                />
                <text
                  x={plotRight - 4}
                  y={ys(yMedian) - 5}
                  fontSize={11}
                  fill={theme.ink2}
                  textAnchor="end"
                  paintOrder="stroke"
                  stroke={theme.surface}
                  strokeWidth={3}
                >
                  {`Median ${formatValue(yMedian, yDef)}`}
                </text>
              </g>
            )}
            <g
              fontSize={12}
              fontWeight={700}
              fill={theme.ink2}
              paintOrder="stroke"
              stroke={theme.surface}
              strokeWidth={3}
              strokeLinejoin="round"
            >
              {captions.map((c) => (
                <text key={c.text} x={c.x} y={c.y} textAnchor={c.anchor}>
                  {c.text}
                </text>
              ))}
            </g>
            {/* Names first, so their halos never cut into a neighbouring mark. */}
            {labels.map((l) => {
              const on = highlight.has(l.id);
              return (
                <g key={l.id}>
                  {l.leader && (
                    <line
                      x1={l.leader.x1}
                      y1={l.leader.y1}
                      x2={l.leader.x2}
                      y2={l.leader.y2}
                      stroke={theme.ink2}
                      strokeWidth={0.75}
                    />
                  )}
                  <text
                    x={l.x}
                    y={l.y}
                    fontSize={12}
                    fontWeight={on ? 700 : 400}
                    fill={theme.ink}
                    textAnchor={l.anchor}
                    paintOrder="stroke"
                    stroke={theme.surface}
                    strokeWidth={3}
                    strokeLinejoin="round"
                  >
                    {l.text}
                  </text>
                </g>
              );
            })}
            {points.map((p) => {
              const on = highlight.has(p.entry.id);
              const context = !on && !labelAll && colorBy === 'none' && !size;
              // Under a colour or size encoding, picks keep an ink ring and the rest recede.
              const receded = !on && highlight.size > 0 && (colorBy !== 'none' || size !== null);
              return (
                <Marker
                  key={p.entry.id}
                  shape={p.shape}
                  x={p.x}
                  y={p.y}
                  size={(on ? Math.max(p.r + 2, 6) : p.r) * 2}
                  fill={p.fill}
                  ring={context ? 'none' : on && colorBy !== 'none' ? theme.ink : theme.surface}
                  opacity={receded ? 0.35 : context ? 0.6 : size ? 0.75 : 1}
                />
              );
            })}
            {line && (
              <g>
                <line
                  x1={line.a.x}
                  y1={line.a.y}
                  x2={line.b.x}
                  y2={line.b.y}
                  stroke={theme.ink}
                  strokeWidth={2}
                  strokeLinecap="round"
                />
                <text
                  x={line.label.x}
                  y={line.label.y}
                  fontSize={12}
                  fontWeight={700}
                  fill={theme.ink}
                  textAnchor="end"
                  paintOrder="stroke"
                  stroke={theme.surface}
                  strokeWidth={3}
                  strokeLinejoin="round"
                >
                  {line.label.text}
                </text>
              </g>
            )}
            {active && (
              <circle
                data-export="exclude"
                cx={active.cx}
                cy={active.cy}
                r={(points.find((p) => p.entry.id === active.id)?.r ?? base) + 6}
                fill="none"
                stroke={theme.ink}
                strokeWidth={2}
              />
            )}
          </g>
        </ChartSvg>
      )}
    </Interactive>
  );
}

interface LegendInput {
  theme: ChartBase['theme'];
  positions: readonly Position[];
  color: ResolvedMetric | null;
  size: ResolvedMetric | null;
  sizeRange: [number, number] | null;
  divergent: (p: number) => string;
}

interface LegendItem {
  key: string;
  w: number;
  node: (x: number, y: number) => ReactNode;
}

/** Keys for the encodings beyond position: colour (positions or a metric) and size. */
function legendItems(input: LegendInput): LegendItem[] {
  const { theme, positions, color, size, sizeRange, divergent } = input;
  const items: LegendItem[] = positions.map((p) => {
    const slot = POSITION_ORDER.indexOf(p);
    const text = POSITION_LABEL[p];
    return {
      key: p,
      w: textWidth(text, 13) + 20,
      node: (x, y) => (
        <g key={p}>
          <Marker
            shape={SHAPES[slot] ?? 'circle'}
            x={x + 6}
            y={y - 4}
            size={11}
            fill={theme.series[slot] ?? theme.point}
            ring={theme.surface}
          />
          <text x={x + 18} y={y} fontSize={13} fill={theme.ink}>
            {text}
          </text>
        </g>
      ),
    };
  });
  if (color) {
    const label = `Colour: ${color.def.short_label} percentile`;
    const lw = textWidth(label, 13);
    items.push({
      key: 'color',
      w: lw + 140,
      node: (x, y) => (
        <g key="color">
          <text x={x} y={y} fontSize={13} fill={theme.ink}>
            {label}
          </text>
          {[0, 25, 50, 75, 100].map((s, i) => (
            <rect
              key={s}
              x={x + lw + 10 + i * 18}
              y={y - 11}
              width={16}
              height={12}
              rx={2}
              fill={divergent(s)}
            />
          ))}
          <text x={x + lw + 104} y={y} fontSize={12} fill={theme.ink2}>
            0–100
          </text>
        </g>
      ),
    });
  }
  if (size && sizeRange) {
    const label = `Size: ${size.def.short_label}`;
    const [small, big] = [sizeRange[0], sizeRange[1] * 0.6];
    const textX = small * 2 + big * 2 + 12;
    items.push({
      key: 'size',
      w: textWidth(label, 13) + textX,
      node: (x, y) => (
        <g key="size">
          <circle cx={x + small} cy={y - 4} r={small} fill={theme.point} />
          <circle cx={x + small * 2 + 4 + big} cy={y - 4} r={big} fill={theme.point} />
          <text x={x + textX} y={y} fontSize={13} fill={theme.ink}>
            {label}
          </text>
        </g>
      ),
    });
  }
  return items;
}

/** Flows legend items left to right, wrapping onto new rows when they run out of room. */
function flow(items: readonly LegendItem[], left: number, baseline: number, width: number) {
  let x = left;
  let y = baseline;
  let rows = items.length > 0 ? 1 : 0;
  const nodes = items.map((item) => {
    if (x > left && x + item.w > left + width) {
      x = left;
      y += 26;
      rows += 1;
    }
    const node = item.node(x, y);
    x += item.w + 20;
    return node;
  });
  return { nodes, rows };
}
