import type { Card, MetricDef, SourceAttribution } from '../api/types';
import { ordinal } from '../lib/format';
import type { ChartTheme } from '../theme/chartTheme';
import { ChartSvg } from './ChartSvg';
import { compareSummary, compareTitle } from './describe';
import { FOOTER_HEIGHT, headerLayout } from './header';
import { Marker } from './markers';
import { SHAPES } from './shapes';
import { textWidth, truncate } from './text';

export interface CompareContext {
  seasonLabel: string;
  situationLabel: string;
  minToi: number;
  sources: readonly SourceAttribution[];
}

interface Props {
  id: string;
  cards: readonly Card[];
  metricIds: readonly string[];
  metrics: ReadonlyMap<string, MetricDef>;
  context: CompareContext;
  width: number;
  theme: ChartTheme;
}

/**
 * Percentile dot plot for two or three players. Each row is a metric; each player
 * is a marker (distinct colour and shape) on a shared 0–100 percentile axis.
 */
export function CompareChart({ id, cards, metricIds, metrics, context, width, theme }: Props) {
  const narrow = width < 560;
  const header = headerLayout(width, compareTitle(cards), [
    `${context.seasonLabel} regular season, ${context.situationLabel}. Each player is ranked against their own position group (minimum ${context.minToi} minutes).`,
  ]);
  const pad = header.padding;
  const rowHeight = narrow ? 52 : 38;
  // The label column fits the longest label, up to 38% of the width (then truncates).
  const longest = Math.max(0, ...metricIds.map((m) => textWidth(metrics.get(m)?.label ?? m, 14)));
  const labelWidth = narrow ? 0 : Math.min(Math.max(160, longest + 24), width * 0.38);
  const plotX = pad + labelWidth;
  const plotWidth = width - pad - plotX - 8;
  const xFor = (p: number) => plotX + (Math.max(0, Math.min(100, p)) / 100) * plotWidth;

  // Legend: wraps onto several lines on narrow screens.
  const legendTop = header.height + 4;
  const legendItems: { x: number; y: number; card: Card; index: number }[] = [];
  let lx = pad;
  let ly = legendTop + 12;
  cards.forEach((card, index) => {
    const label = `${card.player.name} (${card.player.team})`;
    const w = 26 + textWidth(label, 14) + 18;
    if (lx + w > width - pad && lx > pad) {
      lx = pad;
      ly += 26;
    }
    legendItems.push({ x: lx, y: ly, card, index });
    lx += w;
  });
  const axisTop = ly + 30;
  const rowsTop = axisTop + 20;
  const rows = metricIds.filter((m) => metrics.has(m));
  const rowsBottom = rowsTop + rows.length * rowHeight;
  const height = rowsBottom + 20 + FOOTER_HEIGHT;
  const ticks = [0, 25, 50, 75, 100];

  return (
    <ChartSvg
      id={id}
      width={width}
      height={height}
      header={header}
      title={`${compareTitle(cards)}, ${context.seasonLabel}`}
      summary={compareSummary(cards, rows, metrics)}
      sources={context.sources}
      theme={theme}
    >
      <g>
        {legendItems.map(({ x, y, card, index }) => (
          <g key={card.player.id}>
            <Marker
              shape={SHAPES[index] ?? 'circle'}
              x={x + 8}
              y={y - 5}
              size={12}
              fill={theme.series[index] ?? theme.point}
              ring={theme.surface}
            />
            <text x={x + 22} y={y} fontSize={14} fontWeight={700} fill={theme.ink}>
              {card.player.name}
              <tspan fontWeight={400} fill={theme.ink2}>{` (${card.player.team})`}</tspan>
            </text>
          </g>
        ))}
      </g>

      <g aria-hidden="true">
        {ticks.map((t) => (
          <g key={t}>
            <line
              x1={xFor(t)}
              x2={xFor(t)}
              y1={rowsTop - 4}
              y2={rowsBottom}
              stroke={t === 50 ? theme.axis : theme.grid}
            />
            <text x={xFor(t)} y={axisTop + 6} fontSize={12} fill={theme.ink2} textAnchor="middle">
              {t === 0 ? '0' : t === 100 ? '100th' : `${t}`}
            </text>
          </g>
        ))}
        <text x={plotX} y={axisTop - 10} fontSize={12} fill={theme.ink2}>
          Percentile, higher is better
        </text>
      </g>

      {rows.map((metricId, rowIndex) => {
        const def = metrics.get(metricId);
        if (!def) return null;
        const rowY = rowsTop + rowIndex * rowHeight;
        const centerY = rowY + (narrow ? 34 : rowHeight / 2);
        const values = cards.map(
          (c) => c.metrics.find((m) => m.id === metricId)?.percentile ?? null,
        );
        const present = values.filter((v): v is number => v !== null);
        const spread =
          present.length > 1 ? ([Math.min(...present), Math.max(...present)] as const) : null;
        return (
          <g key={metricId}>
            {rowIndex % 2 === 0 && (
              <rect
                x={pad - 6}
                y={rowY}
                width={width - pad * 2 + 12}
                height={rowHeight}
                fill={theme.track}
                opacity={0.55}
                rx={4}
              />
            )}
            <text x={pad} y={narrow ? rowY + 17 : centerY + 5} fontSize={14} fill={theme.ink}>
              {truncate(def.label, narrow ? width - pad * 2 : labelWidth - 12, 14)}
            </text>
            {spread && (
              <line
                x1={xFor(spread[0])}
                x2={xFor(spread[1])}
                y1={centerY}
                y2={centerY}
                stroke={theme.axis}
                strokeWidth={2}
              />
            )}
            {cards.map((card, i) => {
              const v = values[i] ?? null;
              if (v === null) return null;
              const offset = (i - (cards.length - 1) / 2) * 6;
              return (
                <g key={card.player.id}>
                  <title>{`${card.player.name}: ${def.label}, ${ordinal(v)} percentile`}</title>
                  <Marker
                    shape={SHAPES[i] ?? 'circle'}
                    x={xFor(v)}
                    y={centerY + offset}
                    size={13}
                    fill={theme.series[i] ?? theme.point}
                    ring={theme.surface}
                  />
                </g>
              );
            })}
          </g>
        );
      })}
    </ChartSvg>
  );
}
