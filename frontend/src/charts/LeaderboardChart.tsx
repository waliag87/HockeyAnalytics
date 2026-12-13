import { scaleLinear } from 'd3-scale';
import type { MetricDef, SourceAttribution } from '../api/types';
import { formatValue } from '../lib/format';
import type { ChartTheme } from '../theme/chartTheme';
import { ChartSvg } from './ChartSvg';
import { leaderboardSummary } from './describe';
import { FOOTER_HEIGHT, headerLayout } from './header';
import { textWidth, truncate } from './text';

export interface LeaderboardRow {
  id: string;
  name: string;
  /** Team code or other qualifier shown after the name. */
  detail: string;
  value: number;
}

interface Props {
  id: string;
  title: string;
  subtitles: readonly string[];
  rows: readonly LeaderboardRow[];
  def: MetricDef;
  sources: readonly SourceAttribution[];
  width: number;
  theme: ChartTheme;
}

/** Ranked horizontal bars. Bars start at zero; negative values extend left. */
export function LeaderboardChart({
  id,
  title,
  subtitles,
  rows,
  def,
  sources,
  width,
  theme,
}: Props) {
  const narrow = width < 560;
  const header = headerLayout(width, title, subtitles);
  const pad = header.padding;
  // Narrow charts stack each name above its bar, so names are never cut short.
  const rowHeight = narrow ? 50 : 32;
  const barHeight = 18;
  const rankWidth = 30;
  const nameWidth = narrow ? 0 : Math.min(260, width * 0.3);
  const valueRoom = Math.max(56, ...rows.map((r) => textWidth(formatValue(r.value, def), 13) + 14));
  const values = rows.map((r) => r.value);
  const min = Math.min(0, ...values);
  const max = Math.max(0, ...values);
  const left = pad + rankWidth + nameWidth + (min < 0 ? valueRoom : 0);
  const right = width - pad - (max > 0 ? valueRoom : 0);
  const x = scaleLinear()
    .domain([min, max === min ? min + 1 : max])
    .range([left, right]);
  const top = header.height + 14;
  const height = top + rows.length * rowHeight + 18 + FOOTER_HEIGHT;
  const zero = x(0);

  return (
    <ChartSvg
      id={id}
      width={width}
      height={height}
      header={header}
      title={title}
      summary={leaderboardSummary(rows, def, (rows[0]?.value ?? 0) < (rows.at(-1)?.value ?? 0))}
      sources={sources}
      theme={theme}
    >
      <line
        x1={zero}
        x2={zero}
        y1={top - 6}
        y2={top + rows.length * rowHeight}
        stroke={theme.axis}
      />
      {rows.map((row, i) => {
        const rowY = top + i * rowHeight;
        const barY = rowY + (narrow ? 26 : 8);
        const nameY = narrow ? rowY + 18 : barY + 13;
        const end = x(row.value);
        const negative = row.value < 0;
        const label = row.name;
        const nameRoom = narrow ? width - pad * 2 - rankWidth : nameWidth;
        const nameText = truncate(label, nameRoom - textWidth(` ${row.detail}`, 13) - 10, 14);
        return (
          <g key={row.id}>
            <text
              x={pad + rankWidth - 8}
              y={nameY}
              fontSize={13}
              fill={theme.ink2}
              textAnchor="end"
            >
              {i + 1}
            </text>
            <text x={pad + rankWidth} y={nameY} fontSize={14} fill={theme.ink}>
              {nameText}
              {row.detail && <tspan fill={theme.ink2} fontSize={13}>{` ${row.detail}`}</tspan>}
            </text>
            <rect
              x={Math.min(zero, end)}
              y={barY}
              width={Math.max(2, Math.abs(end - zero))}
              height={barHeight}
              rx={4}
              fill={theme.series[0]}
            />
            <text
              x={negative ? end - 6 : end + 6}
              y={barY + 13}
              fontSize={13}
              fill={theme.ink}
              textAnchor={negative ? 'end' : 'start'}
            >
              {formatValue(row.value, def)}
            </text>
          </g>
        );
      })}
    </ChartSvg>
  );
}
