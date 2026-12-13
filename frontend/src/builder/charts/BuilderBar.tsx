import { scaleLinear } from 'd3-scale';
import { useMemo } from 'react';
import { ChartSvg } from '../../charts/ChartSvg';
import { headerLayout, wantsCompactHeader } from '../../charts/header';
import { Interactive, type Mark } from '../../charts/Interactive';
import { textWidth, truncate } from '../../charts/text';
import { percentileScale } from '../../lib/color';
import type { Entry } from '../data';
import type { ResolvedMetric } from '../formula';
import type { Scale } from '../spec';
import { formatPlotted, formatTick, valueWithRank, type ChartBase } from './common';
import { barGeometry, prefersDots } from './layout';
import { barSummary, type BarRow } from './model';

interface Props extends ChartBase {
  rows: readonly BarRow[];
  slot: ResolvedMetric;
  scale: Scale;
  median: number | null;
}

export function BuilderBar(props: Props) {
  const { id, title, subtitles, sources, width, theme, highlight, paint, onToggle } = props;
  const { rows, slot, scale, median } = props;
  const header = headerLayout(width, title, subtitles, {
    compact: wantsCompactHeader(width, props.height),
  });
  const pad = header.padding;
  const geo = barGeometry(width, props.height, header, rows);
  const { stacked, top, rowHeight, barHeight, gaps, offsets, bodyHeight, height } = geo;
  const rankWidth = 30;
  const dots = prefersDots(
    rows.map((r) => r.value),
    scale === 'percentile',
  );

  const showDetail = rows.some((r) => r.entry.position !== null);
  const nameSize = rowHeight < 22 ? 12 : 14;
  const nameText = (e: Entry) => (showDetail ? `${e.name} ${e.detail}` : e.name);
  // The name column is as wide as the longest name, so no space is wasted beside it.
  const nameWidth = stacked
    ? 0
    : Math.min(
        width * 0.36,
        Math.max(90, ...rows.map((r) => textWidth(nameText(r.entry), nameSize) + 12)),
      );
  const valueRoom = 56;
  const plotLeft = pad + rankWidth + nameWidth;
  const plotRight = width - pad - valueRoom;

  const x = useMemo(() => {
    const values = rows.map((r) => r.value);
    if (scale === 'percentile') return scaleLinear().domain([0, 100]).range([plotLeft, plotRight]);
    if (dots) {
      const lo = Math.min(...values);
      const hi = Math.max(...values);
      const span = hi - lo || Math.abs(hi) || 1;
      return scaleLinear()
        .domain([lo - span * 0.08, hi + span * 0.08])
        .range([plotLeft, plotRight])
        .nice(4);
    }
    return scaleLinear()
      .domain([Math.min(0, ...values), Math.max(0, ...values)])
      .range([plotLeft, plotRight])
      .nice();
  }, [rows, scale, dots, plotLeft, plotRight]);
  const base = dots ? x(x.domain()[0] ?? 0) : x(0);
  const divergent = useMemo(() => percentileScale(theme.diverging), [theme.diverging]);
  const reference = scale === 'percentile' ? 50 : median;
  const ticks = dots ? x.ticks(4) : [];
  const rowY = (i: number) => top + i * rowHeight + (offsets[i] ?? 0);

  const marks: Mark[] = useMemo(
    () =>
      rows.map((r, i) => {
        const y = top + i * rowHeight + (offsets[i] ?? 0);
        return {
          id: r.entry.id,
          cx: dots ? x(r.value) : Math.max(x(r.value), x(0)),
          cy: y + rowHeight / 2,
          box: { x0: pad, y0: y, x1: width - pad, y1: y + rowHeight },
          name: r.entry.name,
          detail: r.entry.detail,
          rows: [
            { label: 'Rank', value: String(r.rank) },
            { label: slot.def.short_label, value: valueWithRank(r.entry, slot) },
          ],
        };
      }),
    [rows, slot, x, dots, top, rowHeight, offsets, pad, width],
  );

  // Value labels sit on a surface-coloured halo, so no rule can strike through them.
  const halo = {
    stroke: theme.surface,
    strokeWidth: 4,
    strokeLinejoin: 'round' as const,
    paintOrder: 'stroke',
  };

  return (
    <Interactive
      title={title}
      marks={marks}
      width={width}
      height={height}
      highlighted={highlight}
      onToggle={onToggle}
      noun="bars"
    >
      {(active) => (
        <ChartSvg
          id={id}
          width={width}
          height={height}
          header={header}
          title={title}
          summary={barSummary(rows, slot, scale)}
          sources={sources}
          theme={theme}
        >
          <g aria-hidden="true">
            {active && (
              <rect
                data-export="exclude"
                x={pad - 6}
                y={(active.box?.y0 ?? 0) + 1}
                width={width - pad * 2 + 12}
                height={rowHeight - 2}
                rx={4}
                fill={theme.track}
              />
            )}
            {/* Rules first, so bars and labels draw over them. */}
            {ticks.map((t) => (
              <g key={t}>
                <line x1={x(t)} x2={x(t)} y1={top - 4} y2={top + bodyHeight} stroke={theme.grid} />
                <text
                  x={x(t)}
                  y={top + bodyHeight + 14}
                  fontSize={12}
                  fill={theme.ink2}
                  textAnchor="middle"
                >
                  {formatTick(t, ticks, slot.def)}
                </text>
              </g>
            ))}
            {reference !== null && (
              <g>
                <line
                  x1={x(reference)}
                  x2={x(reference)}
                  y1={top - 6}
                  y2={top + bodyHeight}
                  stroke={theme.ink2}
                  strokeOpacity={0.55}
                  strokeDasharray="5 4"
                />
                <text
                  x={x(reference)}
                  y={top - 11}
                  fontSize={12}
                  fill={theme.ink2}
                  textAnchor="middle"
                >
                  {scale === 'percentile'
                    ? '50th percentile'
                    : `Median ${formatPlotted(reference, slot, scale)}`}
                </text>
              </g>
            )}
            {!dots && (
              <line x1={base} x2={base} y1={top - 4} y2={top + bodyHeight} stroke={theme.axis} />
            )}
            {rows.map((r, i) => {
              const y = rowY(i);
              const barY = y + (stacked ? 24 : (rowHeight - barHeight) / 2);
              const mid = barY + barHeight / 2;
              const nameY = stacked ? y + 17 : mid + nameSize * 0.36;
              const end = x(r.value);
              const negative = !dots && end < base;
              const on = highlight.has(r.entry.id);
              const pct = r.entry.percentiles[slot.id];
              const fill = on
                ? (paint.get(r.entry.id) ?? theme.highlight)
                : scale === 'percentile' && pct != null
                  ? divergent(pct)
                  : theme.bar;
              const room = stacked ? width - pad * 2 - rankWidth : nameWidth - 10;
              const detailWidth = showDetail ? textWidth(` ${r.entry.detail}`, nameSize - 1) : 0;
              return (
                <g key={r.entry.id}>
                  {gaps[i] ? (
                    <text
                      x={pad + rankWidth - 8}
                      y={y - 2}
                      fontSize={13}
                      fill={theme.ink2}
                      textAnchor="end"
                    >
                      ⋯
                    </text>
                  ) : null}
                  <text
                    x={pad + rankWidth - 8}
                    y={nameY}
                    fontSize={nameSize - 1}
                    fill={theme.ink2}
                    textAnchor="end"
                  >
                    {r.rank}
                  </text>
                  <text
                    x={pad + rankWidth}
                    y={nameY}
                    fontSize={nameSize}
                    fontWeight={on ? 700 : 500}
                    fill={theme.ink}
                    {...(stacked ? halo : {})}
                  >
                    {truncate(r.entry.name, room - detailWidth, nameSize)}
                    {showDetail && (
                      <tspan
                        fill={theme.ink2}
                        fontSize={nameSize - 1}
                        fontWeight={400}
                      >{` ${r.entry.detail}`}</tspan>
                    )}
                  </text>
                  {dots ? (
                    <>
                      <line
                        x1={base}
                        x2={end}
                        y1={mid}
                        y2={mid}
                        stroke={on ? fill : theme.grid}
                        strokeWidth={on ? 2 : 1.5}
                      />
                      <circle
                        cx={end}
                        cy={mid}
                        r={Math.max(3.5, Math.min(6, barHeight / 2 + 1))}
                        fill={fill}
                        stroke={theme.surface}
                        strokeWidth={1.5}
                      />
                    </>
                  ) : (
                    <rect
                      x={Math.min(base, end)}
                      y={barY}
                      width={Math.max(2, Math.abs(end - base))}
                      height={barHeight}
                      rx={Math.min(4, barHeight / 2)}
                      fill={fill}
                    />
                  )}
                  <text
                    x={negative ? end - 8 : end + 8}
                    y={mid + 4.5}
                    fontSize={nameSize - 1}
                    fontWeight={on ? 700 : 500}
                    fill={theme.ink}
                    textAnchor={negative ? 'end' : 'start'}
                    {...halo}
                  >
                    {formatPlotted(r.value, slot, scale)}
                  </text>
                </g>
              );
            })}
          </g>
        </ChartSvg>
      )}
    </Interactive>
  );
}
