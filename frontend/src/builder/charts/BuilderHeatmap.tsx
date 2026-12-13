import { useMemo } from 'react';
import { ChartSvg } from '../../charts/ChartSvg';
import { FOOTER_HEIGHT, headerLayout } from '../../charts/header';
import { Interactive, type Mark } from '../../charts/Interactive';
import { textWidth, truncate, wrapLines } from '../../charts/text';
import { percentileScale, readableInk } from '../../lib/color';
import { formatPercentile, formatValue } from '../../lib/format';
import { lightChartTheme } from '../../theme/chartTheme';
import type { Entry } from '../data';
import type { ResolvedMetric } from '../formula';
import type { Scale } from '../spec';
import { valueWithRank, type ChartBase } from './common';
import { heatmapSummary } from './model';

interface Props extends ChartBase {
  rows: readonly Entry[];
  slots: readonly ResolvedMetric[];
  /** What each cell prints: the value, or the percentile. Colour is always the percentile. */
  scale: Scale;
}

const DARK_INK = lightChartTheme.ink;
const LIGHT_INK = '#ffffff';

export function BuilderHeatmap(props: Props) {
  const { id, title, subtitles, sources, width, theme, highlight, onToggle, rows, slots, scale } =
    props;
  const narrow = width < 560;
  const header = headerLayout(width, title, subtitles);
  const pad = header.padding;
  const showDetail = rows.some((r) => r.position !== null) && !narrow;
  const nameWidth = Math.min(
    narrow ? 112 : 240,
    Math.max(
      90,
      ...rows.map((r) => textWidth(showDetail ? `${r.name} ${r.team}` : r.name, 14) + 14),
    ),
  );
  const gridLeft = pad + nameWidth;
  const gridRight = width - pad;
  const cellW = (gridRight - gridLeft) / Math.max(1, slots.length);
  const cellH = narrow ? 30 : 34;
  const fitCell = (gridTopAt: number) =>
    props.height
      ? Math.round(
          Math.min(
            cellH,
            Math.max(
              20,
              (props.height - gridTopAt - 18 - FOOTER_HEIGHT) / Math.max(rows.length, 1),
            ),
          ),
        )
      : cellH;
  const columnFont = narrow ? 11 : 12;

  const columnLines = useMemo(
    () => slots.map((s) => wrapLines(s.def.short_label, cellW - 6, columnFont).slice(0, 3)),
    [slots, cellW, columnFont],
  );
  const columnHeight = Math.max(1, ...columnLines.map((l) => l.length)) * (columnFont + 3);
  const legendTop = header.height + 6;
  const gridTop = legendTop + 34 + columnHeight + 8;
  const rowH = fitCell(gridTop);
  const gridBottom = gridTop + rows.length * rowH;
  const height = gridBottom + 18 + FOOTER_HEIGHT;
  const colour = useMemo(() => percentileScale(theme.diverging), [theme.diverging]);
  const cellText = (e: Entry, s: ResolvedMetric) =>
    scale === 'percentile'
      ? formatPercentile(e.percentiles[s.id])
      : formatValue(e.values[s.id], s.def);

  const marks: Mark[] = useMemo(
    () =>
      rows.flatMap((e, r) =>
        slots.map((s, c) => {
          const x0 = gridLeft + c * cellW;
          const y0 = gridTop + r * rowH;
          return {
            id: `${e.id}|${s.id}`,
            cx: x0 + cellW / 2,
            cy: y0 + rowH / 2,
            box: { x0, y0, x1: x0 + cellW, y1: y0 + rowH },
            name: e.name,
            detail: e.detail,
            rows: [{ label: s.def.label, value: valueWithRank(e, s) }],
          };
        }),
      ),
    [rows, slots, gridLeft, gridTop, cellW, rowH],
  );

  return (
    <Interactive
      title={title}
      marks={marks}
      width={width}
      height={height}
      onToggle={onToggle ? (markId) => onToggle(markId.split('|')[0] ?? markId) : undefined}
      noun="cells"
    >
      {(active) => (
        <ChartSvg
          id={id}
          width={width}
          height={height}
          header={header}
          title={title}
          summary={heatmapSummary(rows, slots)}
          sources={sources}
          theme={theme}
        >
          <g aria-hidden="true">
            <text x={pad} y={legendTop + 18} fontSize={13} fill={theme.ink}>
              Percentile
            </text>
            {[0, 25, 50, 75, 100].map((p, i) => {
              const lx = pad + textWidth('Percentile', 13) + 12 + i * 44;
              return (
                <g key={p}>
                  <rect x={lx} y={legendTop + 6} width={40} height={16} rx={3} fill={colour(p)} />
                  <text
                    x={lx + 20}
                    y={legendTop + 18}
                    fontSize={11}
                    fontWeight={700}
                    fill={readableInk(colour(p), DARK_INK, LIGHT_INK)}
                    textAnchor="middle"
                  >
                    {p}
                  </text>
                </g>
              );
            })}
            {slots.map((s, c) => (
              <text
                key={s.id}
                fontSize={columnFont}
                fontWeight={700}
                fill={theme.ink}
                textAnchor="middle"
              >
                {(columnLines[c] ?? []).map((line, k, all) => (
                  <tspan
                    key={k}
                    x={gridLeft + c * cellW + cellW / 2}
                    y={gridTop - 8 - (all.length - 1 - k) * (columnFont + 3)}
                  >
                    {line}
                  </tspan>
                ))}
              </text>
            ))}
            {rows.map((e, r) => {
              const y0 = gridTop + r * rowH;
              const on = highlight.has(e.id);
              return (
                <g key={e.id}>
                  <text
                    x={pad}
                    y={y0 + rowH / 2 + 5}
                    fontSize={narrow ? 13 : 14}
                    fontWeight={on ? 700 : 400}
                    fill={theme.ink}
                  >
                    {truncate(narrow ? e.label : e.name, nameWidth - (showDetail ? 50 : 10), 14)}
                    {showDetail && (
                      <tspan fill={theme.ink2} fontSize={12} fontWeight={400}>{` ${e.team}`}</tspan>
                    )}
                  </text>
                  {slots.map((s, c) => {
                    const p = e.percentiles[s.id];
                    const fill = p == null ? theme.track : colour(p);
                    return (
                      <g key={s.id}>
                        {/* A 2px surface gap separates neighbouring cells. */}
                        <rect
                          x={gridLeft + c * cellW + 1}
                          y={y0 + 1}
                          width={cellW - 2}
                          height={rowH - 2}
                          rx={3}
                          fill={fill}
                        />
                        <text
                          x={gridLeft + c * cellW + cellW / 2}
                          y={y0 + rowH / 2 + 4.5}
                          fontSize={narrow ? 11 : 13}
                          fontWeight={600}
                          fill={p == null ? theme.ink2 : readableInk(fill, DARK_INK, LIGHT_INK)}
                          textAnchor="middle"
                        >
                          {cellText(e, s)}
                        </text>
                      </g>
                    );
                  })}
                </g>
              );
            })}
            {active?.box && (
              <rect
                data-export="exclude"
                x={active.box.x0}
                y={active.box.y0}
                width={active.box.x1 - active.box.x0}
                height={active.box.y1 - active.box.y0}
                rx={4}
                fill="none"
                stroke={theme.ink}
                strokeWidth={2.5}
              />
            )}
          </g>
        </ChartSvg>
      )}
    </Interactive>
  );
}
