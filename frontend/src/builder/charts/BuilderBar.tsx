import { scaleLinear } from 'd3-scale';
import { useMemo } from 'react';
import { ChartSvg } from '../../charts/ChartSvg';
import { FOOTER_HEIGHT, headerLayout } from '../../charts/header';
import { Interactive, type Mark } from '../../charts/Interactive';
import { textWidth, truncate } from '../../charts/text';
import { percentileScale } from '../../lib/color';
import type { Entry } from '../data';
import type { ResolvedMetric } from '../formula';
import type { Scale } from '../spec';
import { formatPlotted, valueWithRank, type ChartBase } from './common';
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
  const narrow = width < 560;
  const header = headerLayout(width, title, subtitles);
  const pad = header.padding;
  const rankWidth = 34;
  const top = header.height + 34;
  // In a fixed artboard the rows share the height left; otherwise they are a set size.
  const fitted =
    props.height && !narrow
      ? (props.height - top - 16 - FOOTER_HEIGHT) / Math.max(rows.length, 1)
      : null;
  const rowHeight = narrow ? 46 : Math.round(Math.min(34, Math.max(18, fitted ?? 32)));
  const barHeight = narrow ? 14 : Math.round(rowHeight * 0.58);
  // A gap marks a jump in rank, where a highlighted entry sits outside the top rows.
  const gaps = rows.map((r, i): number =>
    i > 0 && Math.abs(r.rank - (rows[i - 1]?.rank ?? 0)) > 1 ? 14 : 0,
  );
  const offsets = gaps.map((_, i) => gaps.slice(0, i + 1).reduce((a, b) => a + b, 0));
  const bodyHeight = rows.length * rowHeight + (offsets.at(-1) ?? 0);
  const height = top + bodyHeight + 16 + FOOTER_HEIGHT;

  const showDetail = rows.some((r) => r.entry.position !== null);
  const nameText = (e: Entry) => (showDetail ? `${e.name} ${e.detail}` : e.name);
  const nameWidth = narrow
    ? 0
    : Math.min(
        width * 0.36,
        Math.max(120, ...rows.map((r) => textWidth(nameText(r.entry), 14) + 12)),
      );
  const valueRoom = 64;
  const plotLeft = pad + rankWidth + nameWidth;
  const plotRight = width - pad - valueRoom;

  const x = useMemo(() => {
    const values = rows.map((r) => r.value);
    const domain: [number, number] =
      scale === 'percentile' ? [0, 100] : [Math.min(0, ...values), Math.max(0, ...values)];
    return scaleLinear().domain(domain).range([plotLeft, plotRight]).nice();
  }, [rows, scale, plotLeft, plotRight]);
  const zero = x(0);
  const divergent = useMemo(() => percentileScale(theme.diverging), [theme.diverging]);
  const reference = scale === 'percentile' ? 50 : median;

  const marks: Mark[] = useMemo(
    () =>
      rows.map((r, i) => {
        const rowY = top + i * rowHeight + (offsets[i] ?? 0);
        return {
          id: r.entry.id,
          cx: Math.max(x(r.value), zero),
          cy: rowY + rowHeight / 2,
          box: { x0: pad, y0: rowY, x1: width - pad, y1: rowY + rowHeight },
          name: r.entry.name,
          detail: r.entry.detail,
          rows: [
            { label: 'Rank', value: String(r.rank) },
            { label: slot.def.short_label, value: valueWithRank(r.entry, slot) },
          ],
        };
      }),
    // offsets derive from rows.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [rows, slot, x, zero, top, rowHeight, pad, width],
  );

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
            {reference !== null && (
              <g>
                <line
                  x1={x(reference)}
                  x2={x(reference)}
                  y1={top - 8}
                  y2={top + bodyHeight}
                  stroke={theme.ink2}
                  strokeOpacity={0.55}
                  strokeDasharray="5 4"
                />
                <text
                  x={x(reference)}
                  y={top - 14}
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
            <line x1={zero} x2={zero} y1={top - 6} y2={top + bodyHeight} stroke={theme.axis} />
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
            {rows.map((r, i) => {
              const rowY = top + i * rowHeight + (offsets[i] ?? 0);
              const barY = rowY + (narrow ? 24 : (rowHeight - barHeight) / 2);
              const nameY = narrow ? rowY + 17 : barY + barHeight / 2 + 5;
              const end = x(r.value);
              const negative = end < zero;
              const on = highlight.has(r.entry.id);
              const pct = r.entry.percentiles[slot.id];
              const fill = on
                ? (paint.get(r.entry.id) ?? theme.highlight)
                : scale === 'percentile' && pct != null
                  ? divergent(pct)
                  : theme.bar;
              const room = narrow ? width - pad * 2 - rankWidth : nameWidth - 10;
              return (
                <g key={r.entry.id}>
                  {gaps[i] ? (
                    <text
                      x={pad + rankWidth - 8}
                      y={rowY - 2}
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
                    fontSize={13}
                    fill={theme.ink2}
                    textAnchor="end"
                  >
                    {r.rank}
                  </text>
                  <text
                    x={pad + rankWidth}
                    y={nameY}
                    fontSize={rowHeight < 24 ? 12 : 14}
                    fontWeight={on ? 700 : 500}
                    fill={theme.ink}
                  >
                    {truncate(
                      r.entry.name,
                      room - (showDetail ? textWidth(` ${r.entry.detail}`, 13) : 0),
                      14,
                    )}
                    {showDetail && (
                      <tspan
                        fill={theme.ink2}
                        fontSize={13}
                        fontWeight={400}
                      >{` ${r.entry.detail}`}</tspan>
                    )}
                  </text>
                  <rect
                    x={Math.min(zero, end)}
                    y={barY}
                    width={Math.max(2, Math.abs(end - zero))}
                    height={barHeight}
                    rx={4}
                    fill={fill}
                  />
                  <text
                    x={negative ? end - 6 : end + 6}
                    y={barY + barHeight / 2 + 4.5}
                    fontSize={13}
                    fontWeight={on ? 700 : 400}
                    fill={theme.ink}
                    textAnchor={negative ? 'end' : 'start'}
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
