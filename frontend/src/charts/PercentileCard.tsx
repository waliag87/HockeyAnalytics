import type { Card, MetricDef, SourceAttribution } from '../api/types';
import { percentileScale } from '../lib/color';
import { formatValue } from '../lib/format';
import type { ChartTheme } from '../theme/chartTheme';
import { ChartSvg } from './ChartSvg';
import { cardSubtitles, cardSummary } from './describe';
import { FOOTER_HEIGHT, headerLayout } from './header';
import { textWidth, truncate } from './text';

export interface CardContext {
  seasonLabel: string;
  situationLabel: string;
  minToi: number;
  sources: readonly SourceAttribution[];
}

interface Props {
  id: string;
  card: Card;
  context: CardContext;
  metrics: ReadonlyMap<string, MetricDef>;
  width: number;
  theme: ChartTheme;
}

const ROW = 40;
const GROUP_GAP = 30;
const KEY_HEIGHT = 44;
/** On narrow cards the key's note drops to its own line. */
const KEY_HEIGHT_NARROW = 82;

/** A JFresh-style percentile card: one bar per metric, coloured from blue (low) to red (high). */
export function PercentileCard({ id, card, context, metrics, width, theme }: Props) {
  const narrow = width < 560;
  const header = headerLayout(width, card.player.name, cardSubtitles(card, context));
  const pad = header.padding;
  const color = percentileScale(theme.diverging);

  // Group consecutive metrics by category, preserving the chosen order.
  type Entry = (typeof card.metrics)[number] & { def: MetricDef };
  const groups: { label: string; entries: Entry[] }[] = [];
  for (const entry of card.metrics) {
    const def = metrics.get(entry.id);
    if (!def) continue;
    const last = groups.at(-1);
    if (last?.label === def.category_label) last.entries.push({ ...entry, def });
    else groups.push({ label: def.category_label, entries: [{ ...entry, def }] });
  }

  // The label column fits the longest label, up to 40% of the width (then truncates).
  const longest = Math.max(
    0,
    ...groups.flatMap((g) => g.entries.map((e) => textWidth(e.def.label, 14))),
  );
  const labelWidth = narrow ? 0 : Math.min(Math.max(180, longest + 24), width * 0.4);
  const valueWidth = narrow ? 64 : 92;
  const barX = pad + labelWidth;
  const barWidth = width - pad * 2 - labelWidth - valueWidth - 40;
  const rowHeight = narrow ? ROW + 18 : ROW;

  const bodyTop = header.height + (narrow ? KEY_HEIGHT_NARROW : KEY_HEIGHT);
  let y = bodyTop;
  const rows: { entry: Entry; y: number }[] = [];
  const groupLabels: { label: string; y: number }[] = [];
  for (const group of groups) {
    groupLabels.push({ label: group.label, y: y + 18 });
    y += GROUP_GAP;
    for (const entry of group.entries) {
      rows.push({ entry, y });
      y += rowHeight;
    }
    y += 6;
  }
  const bodyBottom = y;
  const height = bodyBottom + 16 + FOOTER_HEIGHT;
  const xFor = (p: number) => barX + (Math.max(0, Math.min(100, p)) / 100) * barWidth;

  const keyY = header.height + 6;
  const gradientId = `${id}-key`;

  return (
    <ChartSvg
      id={id}
      width={width}
      height={height}
      header={header}
      title={`${card.player.name}, ${context.seasonLabel} percentile card`}
      summary={cardSummary(card, metrics)}
      sources={context.sources}
      theme={theme}
    >
      <defs>
        <linearGradient id={gradientId}>
          {theme.diverging.map((stop, i) => (
            <stop key={stop} offset={`${i * 25}%`} stopColor={stop} />
          ))}
        </linearGradient>
      </defs>
      <g aria-hidden="true">
        <text x={pad} y={keyY + 14} fontSize={13} fill={theme.ink2}>
          Percentile rank, higher is better
        </text>
        <rect x={pad} y={keyY + 22} width={140} height={8} rx={4} fill={`url(#${gradientId})`} />
        <text
          x={narrow ? pad : pad + 146}
          y={narrow ? keyY + 48 : keyY + 30}
          fontSize={12}
          fill={theme.ink2}
        >
          0 to 100. Grey bars are context, not quality.
        </text>
      </g>

      <text x={xFor(50)} y={bodyTop - 2} fontSize={12} fill={theme.ink2} textAnchor="middle">
        50th
      </text>

      {groupLabels.map((g) => (
        <text
          key={`${g.label}-${g.y}`}
          x={pad}
          y={g.y}
          fontSize={13}
          fontWeight={700}
          fill={theme.ink2}
        >
          {g.label}
        </text>
      ))}

      {rows.map(({ entry, y: rowY }) => {
        const p = entry.percentile;
        const barY = rowY + (narrow ? 26 : 13);
        const neutral = entry.def.polarity === 'neutral';
        const fill = p === null ? theme.track : neutral ? theme.point : color(p);
        const label = truncate(
          entry.def.label,
          narrow ? width - pad * 2 - valueWidth : labelWidth - 12,
          14,
        );
        return (
          <g key={entry.id}>
            <text x={pad} y={narrow ? rowY + 16 : barY + 11} fontSize={14} fill={theme.ink}>
              {label}
            </text>
            <rect x={barX} y={barY} width={barWidth} height={14} rx={4} fill={theme.track} />
            {p !== null && (
              <rect
                x={barX}
                y={barY}
                width={Math.max(4, xFor(p) - barX)}
                height={14}
                rx={4}
                fill={fill}
              />
            )}
            <text
              x={p === null ? barX + 6 : xFor(p) + 6}
              y={barY + 12}
              fontSize={14}
              fontWeight={700}
              fill={p === null ? theme.ink2 : theme.ink}
              className="tabular"
            >
              {p === null ? 'n/a' : Math.round(p)}
            </text>
            <text x={width - pad} y={barY + 12} fontSize={14} fill={theme.ink2} textAnchor="end">
              {formatValue(entry.value, entry.def)}
            </text>
          </g>
        );
      })}
      {/* Median reference: the 50th percentile, drawn over each bar but never through its label. */}
      {rows.map(({ entry, y: rowY }) => {
        const barY = rowY + (narrow ? 26 : 13);
        return (
          <line
            key={entry.id}
            x1={xFor(50)}
            x2={xFor(50)}
            y1={barY - 5}
            y2={barY + 19}
            stroke={theme.axis}
            strokeWidth={1}
          />
        );
      })}
    </ChartSvg>
  );
}
