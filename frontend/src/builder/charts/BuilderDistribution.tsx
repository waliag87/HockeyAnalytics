import { scaleLinear } from 'd3-scale';
import { useMemo } from 'react';
import { ChartSvg } from '../../charts/ChartSvg';
import { axisTitle, isReversed } from '../../charts/describe';
import { FOOTER_HEIGHT, headerLayout } from '../../charts/header';
import { Interactive, type Mark } from '../../charts/Interactive';
import { placeLabels, type Box, type LabelCandidate } from '../../charts/labels';
import { formatValue } from '../../lib/format';
import { median, type ResolvedMetric } from '../formula';
import { bestFirst, padded, tickDef, valueWithRank, type ChartBase } from './common';
import { beeswarm, distributionSummary, type SwarmGroup } from './model';

interface Props extends ChartBase {
  groups: readonly SwarmGroup[];
  slot: ResolvedMetric;
}

export function BuilderDistribution(props: Props) {
  const { id, title, subtitles, sources, width, theme, highlight, paint, onToggle, groups, slot } =
    props;
  const narrow = width < 560;
  const header = headerLayout(width, title, subtitles);
  const pad = header.padding;
  const def = slot.def;
  const total = groups.reduce((n, g) => n + g.entries.length, 0);
  const radius = total > 500 ? 3 : total > 200 ? 3.6 : total > 60 ? 5 : 7;
  const plotLeft = pad + 4;
  const plotRight = width - pad - 4;
  const grouped = groups.length > 1;

  const x = useMemo(() => {
    const values = groups.flatMap((g) =>
      g.entries.map((e) => e.values[slot.id]).filter((v): v is number => v != null),
    );
    const [lo, hi] = padded(values, 0.03);
    return scaleLinear()
      .domain(isReversed(def) ? [hi, lo] : [lo, hi])
      .range([plotLeft, plotRight])
      .nice();
  }, [groups, slot.id, def, plotLeft, plotRight]);

  // Lay out each group's swarm, then stack the groups.
  const layout = useMemo(() => {
    const rows = [];
    let cursor = header.height + 24;
    for (const g of groups) {
      const valid = g.entries.filter((e) => e.values[slot.id] != null);
      const cxs = valid.map((e) => x(e.values[slot.id] ?? 0));
      const offsets = beeswarm(cxs, radius);
      const reach = Math.max(radius * 3, ...offsets.map((o) => Math.abs(o) + radius));
      const centre = cursor + (grouped ? 22 : 0) + reach + 14;
      const dots = valid.map((entry, k) => ({
        entry,
        x: cxs[k] ?? 0,
        y: centre + (offsets[k] ?? 0),
      }));
      const sorted = valid.map((e) => e.values[slot.id] ?? 0).sort((a, b) => a - b);
      rows.push({ group: g, top: cursor, centre, reach, dots, median: median(sorted) });
      cursor = centre + reach + 22;
    }
    return rows;
  }, [groups, slot.id, x, radius, header.height, grouped]);

  const plotBottom = layout.at(-1)
    ? (layout.at(-1)?.centre ?? 0) + (layout.at(-1)?.reach ?? 0) + 12
    : header.height + 80;
  const height = plotBottom + 54 + FOOTER_HEIGHT;
  const dots = layout.flatMap((l) => l.dots);

  const labels = useMemo(() => {
    const cmp = bestFirst(slot, 'value');
    const candidates: LabelCandidate[] = [];
    for (const row of layout) {
      const ranked = [...row.dots].sort((a, b) =>
        cmp(a.entry.values[slot.id] ?? 0, b.entry.values[slot.id] ?? 0),
      );
      const leaders = ranked.slice(0, narrow ? 2 : 3);
      const tail = ranked.slice(-1);
      const picked = [
        ...row.dots.filter((d) => highlight.has(d.entry.id)),
        ...leaders,
        ...(ranked.length > 6 ? tail : []),
      ];
      const seen = new Set<string>();
      for (const d of picked) {
        if (seen.has(d.entry.id)) continue;
        seen.add(d.entry.id);
        candidates.push({ id: d.entry.id, text: d.entry.label, x: d.x, y: d.y });
      }
    }
    const obstacles: Box[] = dots.map((d) => ({
      x0: d.x - radius - 1,
      y0: d.y - radius - 1,
      x1: d.x + radius + 1,
      y1: d.y + radius + 1,
    }));
    return placeLabels(
      candidates,
      { x0: plotLeft, y0: header.height + 16, x1: plotRight, y1: plotBottom },
      12,
      { obstacles },
    );
  }, [
    layout,
    dots,
    highlight,
    slot,
    narrow,
    radius,
    plotLeft,
    plotRight,
    plotBottom,
    header.height,
  ]);

  const marks: Mark[] = useMemo(
    () =>
      [...dots]
        .sort((a, b) => a.x - b.x)
        .map((d) => ({
          id: d.entry.id,
          cx: d.x,
          cy: d.y,
          name: d.entry.name,
          detail: d.entry.detail,
          rows: [{ label: slot.def.short_label, value: valueWithRank(d.entry, slot) }],
        })),
    [dots, slot],
  );

  const ticks = x.ticks(narrow ? 4 : 8);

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
          summary={distributionSummary(groups, slot)}
          sources={sources}
          theme={theme}
        >
          <g aria-hidden="true">
            {ticks.map((t) => (
              <g key={t}>
                <line
                  x1={x(t)}
                  x2={x(t)}
                  y1={header.height + 16}
                  y2={plotBottom}
                  stroke={theme.grid}
                />
                <text
                  x={x(t)}
                  y={plotBottom + 20}
                  fontSize={12}
                  fill={theme.ink2}
                  textAnchor="middle"
                >
                  {formatValue(t, tickDef(def))}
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
              x={(plotLeft + plotRight) / 2}
              y={plotBottom + 44}
              fontSize={13}
              fontWeight={700}
              fill={theme.ink}
              textAnchor="middle"
            >
              {axisTitle(def, 'x')}
            </text>
            {layout.map((row) => (
              <g key={row.group.key}>
                {grouped && (
                  <text
                    x={plotLeft}
                    y={row.top + 14}
                    fontSize={14}
                    fontWeight={700}
                    fill={theme.ink}
                  >
                    {`${row.group.label} (${row.dots.length})`}
                  </text>
                )}
                {row.median !== null && (
                  <g>
                    <line
                      x1={x(row.median)}
                      x2={x(row.median)}
                      y1={row.centre - row.reach - 4}
                      y2={row.centre + row.reach + 4}
                      stroke={theme.ink}
                      strokeWidth={2}
                      strokeDasharray="5 4"
                    />
                    <text
                      x={x(row.median) + 6}
                      y={row.centre + row.reach + 2}
                      fontSize={11}
                      fill={theme.ink2}
                      paintOrder="stroke"
                      stroke={theme.surface}
                      strokeWidth={3}
                    >
                      {`Median ${formatValue(row.median, def)}`}
                    </text>
                  </g>
                )}
              </g>
            ))}
            {dots
              .filter((d) => !highlight.has(d.entry.id))
              .map((d) => (
                <circle
                  key={d.entry.id}
                  cx={d.x}
                  cy={d.y}
                  r={radius}
                  fill={theme.bar}
                  fillOpacity={0.75}
                  stroke={theme.surface}
                  strokeWidth={1}
                />
              ))}
            {dots
              .filter((d) => highlight.has(d.entry.id))
              .map((d) => (
                <circle
                  key={d.entry.id}
                  cx={d.x}
                  cy={d.y}
                  r={Math.max(radius + 2, 6)}
                  fill={paint.get(d.entry.id) ?? theme.highlight}
                  stroke={theme.surface}
                  strokeWidth={2}
                />
              ))}
            {labels.map((l) => {
              const on = highlight.has(l.id);
              return (
                <text
                  key={l.id}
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
              );
            })}
            {active && (
              <circle
                data-export="exclude"
                cx={active.cx}
                cy={active.cy}
                r={radius + 5}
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
