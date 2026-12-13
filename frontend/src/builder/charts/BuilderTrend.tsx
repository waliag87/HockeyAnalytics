import { scaleLinear, scalePoint } from 'd3-scale';
import { useMemo } from 'react';
import { ChartSvg } from '../../charts/ChartSvg';
import { isReversed } from '../../charts/describe';
import { headerLayout, wantsCompactHeader } from '../../charts/header';
import { Interactive, type Mark } from '../../charts/Interactive';
import { textSafe } from '../../lib/color';
import { Marker } from '../../charts/markers';
import { SHAPES } from '../../charts/shapes';
import { textWidth, truncate } from '../../charts/text';
import { formatValue, ordinal } from '../../lib/format';
import type { ResolvedMetric } from '../formula';
import type { Scale } from '../spec';
import {
  formatPlotted,
  formatTick,
  paddedNonNegative,
  percentileDef,
  type ChartBase,
} from './common';
import { spreadEnds, trendSummary, type TrendData, type TrendLine } from './model';

interface Props extends ChartBase {
  data: TrendData;
  slot: ResolvedMetric;
  scale: Scale;
}

export function BuilderTrend(props: Props) {
  const { id, title, subtitles, sources, width, theme, data, slot, scale } = props;
  const narrow = width < 560;
  const header = headerLayout(width, title, subtitles, {
    compact: wantsCompactHeader(width, props.height),
  });
  const pad = header.padding;
  const def = scale === 'percentile' ? percentileDef(slot.def) : slot.def;
  const endName = (l: TrendLine) => (narrow ? l.label : l.name);
  const labelRoom = Math.min(
    narrow ? 96 : 190,
    Math.max(
      64,
      ...data.lines.map((l) => textWidth(endName(l), 13) + 34),
      textWidth('Median', 12) + 22,
    ),
  );
  const plotTop = header.height + 34;
  const plotLeft = pad + (narrow ? 40 : 54);
  const plotRight = width - pad - labelRoom;
  const plotHeight = props.height
    ? Math.max(160, props.height - plotTop - 40 - header.footer)
    : Math.round(Math.max(260, Math.min(460, width * (narrow ? 0.8 : 0.42))));
  const plotBottom = plotTop + plotHeight;
  const height = plotBottom + 40 + header.footer;

  const x = useMemo(
    () =>
      scalePoint<number>()
        .domain(data.seasons.map((s) => s.id))
        .range([plotLeft, plotRight])
        .padding(0.3),
    [data.seasons, plotLeft, plotRight],
  );
  const y = useMemo(() => {
    const values = [...data.lines.flatMap((l) => l.values), ...data.median].filter(
      (v): v is number => v !== null,
    );
    const [lo, hi] = scale === 'percentile' ? [0, 100] : paddedNonNegative(values, 0.1);
    return scaleLinear()
      .domain(scale === 'value' && isReversed(def) ? [hi, lo] : [lo, hi])
      .range([plotBottom, plotTop])
      .nice();
  }, [data, scale, def, plotTop, plotBottom]);

  // A path with a gap wherever a season is missing.
  const path = (values: readonly (number | null)[]) => {
    let d = '';
    let pen = false;
    values.forEach((v, i) => {
      if (v === null) {
        pen = false;
        return;
      }
      d += `${pen ? 'L' : 'M'}${x(data.seasons[i]?.id ?? 0) ?? 0} ${y(v)}`;
      pen = true;
    });
    return d;
  };

  // End labels sit beside each line's last value, spread apart so they never collide.
  const ends = useMemo(() => {
    const items = [
      ...data.lines.map((l, i) => ({ key: l.id, text: endName(l), values: l.values, slot: i })),
      {
        key: 'median',
        text: scale === 'percentile' ? '50th percentile' : 'Median',
        values: data.median,
        slot: -1,
      },
    ];
    const anchors = items.map((it) => {
      const last = it.values.findLastIndex((v) => v !== null);
      return { ...it, index: last, y: last >= 0 ? y(it.values[last] ?? 0) : plotBottom };
    });
    const spread = spreadEnds(
      anchors.map((a) => a.y),
      17,
      plotTop + 6,
      plotBottom - 2,
    );
    return anchors.map((a, k) => ({ ...a, labelY: spread[k] ?? a.y }));
    // endName depends only on `narrow`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [data, y, scale, narrow, plotTop, plotBottom]);

  const marks: Mark[] = useMemo(
    () =>
      data.seasons.flatMap((season, i) =>
        data.lines
          .map((l, k) => ({ l, k }))
          .filter(({ l }) => l.values[i] !== null)
          .map(({ l }) => {
            const v = l.values[i] ?? 0;
            return {
              id: `${l.id}@${season.id}`,
              cx: x(season.id) ?? 0,
              cy: y(v),
              name: l.name,
              detail: `${season.label}${l.details[i] ? `, ${l.details[i]}` : ''}`,
              rows: [
                {
                  label:
                    scale === 'percentile'
                      ? `${slot.def.short_label} percentile`
                      : slot.def.short_label,
                  value: scale === 'percentile' ? ordinal(v) : formatValue(v, slot.def),
                },
                ...(data.median[i] != null
                  ? [
                      {
                        label: scale === 'percentile' ? 'Midpoint' : 'Median',
                        value: formatPlotted(data.median[i] ?? null, slot, scale),
                      },
                    ]
                  : []),
              ],
            };
          }),
      ),
    [data, x, y, scale, slot],
  );

  const yTicks = y.ticks(narrow ? 5 : 6);
  // Full season labels when there is room, "25–26" when not, thinned from the latest
  // season backwards so the newest is always labelled.
  const perSeason = (plotRight - plotLeft) / Math.max(1, data.seasons.length);
  const short = perSeason < 64;
  const every = short ? Math.max(1, Math.ceil(40 / perSeason)) : 1;
  const seasonText = (label: string) => (short ? label.replace(/^\d{2}/, '') : label);

  return (
    <Interactive title={title} marks={marks} width={width} height={height} noun="points">
      {(active) => (
        <ChartSvg
          id={id}
          width={width}
          height={height}
          header={header}
          title={title}
          summary={trendSummary(data, slot, scale)}
          sources={sources}
          theme={theme}
        >
          <g aria-hidden="true">
            {yTicks.map((t) => (
              <g key={t}>
                <line x1={plotLeft} x2={plotRight} y1={y(t)} y2={y(t)} stroke={theme.grid} />
                <text
                  x={plotLeft - 8}
                  y={y(t) + 4}
                  fontSize={12}
                  fill={theme.ink2}
                  textAnchor="end"
                >
                  {formatTick(t, yTicks, def)}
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
            {data.seasons.map((s, i) =>
              (data.seasons.length - 1 - i) % every === 0 ? (
                <text
                  key={s.id}
                  x={x(s.id) ?? 0}
                  y={plotBottom + 20}
                  fontSize={12}
                  fill={theme.ink2}
                  textAnchor="middle"
                >
                  {seasonText(s.label)}
                </text>
              ) : null,
            )}
            <text x={pad} y={plotTop - 14} fontSize={13} fontWeight={700} fill={theme.ink}>
              {narrow
                ? def.short_label
                : `${def.label}${scale === 'value' && isReversed(def) ? ', reversed so better is up' : ''}`}
            </text>
            <path
              d={path(data.median)}
              fill="none"
              stroke={theme.ink2}
              strokeOpacity={0.7}
              strokeWidth={2}
              strokeDasharray="5 4"
            />
            {data.lines.map((l, k) => (
              <g key={l.id}>
                <path
                  d={path(l.values)}
                  fill="none"
                  stroke={theme.series[k] ?? theme.point}
                  strokeWidth={2.5}
                  strokeLinejoin="round"
                  strokeLinecap="round"
                />
                {l.values.map((v, i) =>
                  v === null ? null : (
                    <Marker
                      key={i}
                      shape={SHAPES[k] ?? 'circle'}
                      x={x(data.seasons[i]?.id ?? 0) ?? 0}
                      y={y(v)}
                      size={10}
                      fill={theme.series[k] ?? theme.point}
                      ring={theme.surface}
                    />
                  ),
                )}
              </g>
            ))}
            {ends.map((e) =>
              e.index < 0 ? null : (
                <g key={e.key}>
                  <line
                    x1={(x(data.seasons[e.index]?.id ?? 0) ?? 0) + 8}
                    x2={plotRight + 8}
                    y1={e.y}
                    y2={e.labelY - 4}
                    stroke={theme.grid}
                  />
                  {e.slot >= 0 && (
                    <Marker
                      shape={SHAPES[e.slot] ?? 'circle'}
                      x={plotRight + 17}
                      y={e.labelY - 4.5}
                      size={9}
                      fill={theme.series[e.slot] ?? theme.point}
                      ring="none"
                    />
                  )}
                  <text
                    x={plotRight + (e.slot < 0 ? 12 : 25)}
                    y={e.labelY}
                    fontSize={e.slot < 0 ? 12 : 13}
                    fontWeight={e.slot < 0 ? 400 : 700}
                    fill={
                      e.slot < 0
                        ? theme.ink2
                        : textSafe(theme.series[e.slot] ?? theme.ink, theme.surface, theme.ink)
                    }
                  >
                    {truncate(e.text, labelRoom - (e.slot < 0 ? 14 : 27), e.slot < 0 ? 12 : 13)}
                  </text>
                </g>
              ),
            )}
            {active && (
              <circle
                data-export="exclude"
                cx={active.cx}
                cy={active.cy}
                r={10}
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
