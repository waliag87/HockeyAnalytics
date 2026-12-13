import type { ReactNode } from 'react';
import type { SourceAttribution } from '../api/types';
import type { ChartTheme } from '../theme/chartTheme';
import { FOOTER_HEIGHT, type HeaderLayout } from './header';

interface Props {
  id: string;
  width: number;
  height: number;
  header: HeaderLayout;
  /** Plain-language summary for assistive technology. */
  summary: string;
  title: string;
  sources: readonly SourceAttribution[];
  theme: ChartTheme;
  children: ReactNode;
}

/**
 * The exportable chart canvas: background, title block, credit line and the
 * chart body. Exposed to assistive technology as a single labelled image whose
 * description summarizes the data; the full data is in the adjacent table.
 */
export function ChartSvg({
  id,
  width,
  height,
  header,
  summary,
  title,
  sources,
  theme,
  children,
}: Props) {
  const { padding } = header;
  const titleTop = padding + 14;
  const subtitleTop = titleTop + header.titleLines.length * header.titleSize * 1.02 + 8;
  const credit = `Data: ${sources.map((s) => s.name).join(', ') || 'public sources'}`;
  return (
    <svg
      data-chart=""
      viewBox={`0 0 ${width} ${height}`}
      width="100%"
      role="img"
      aria-labelledby={`${id}-title`}
      aria-describedby={`${id}-desc`}
      fontFamily={theme.fontBody}
      fontWeight={500}
      style={{
        display: 'block',
        height: 'auto',
        maxWidth: '100%',
        fontVariantNumeric: 'tabular-nums',
      }}
    >
      <title id={`${id}-title`}>{title}</title>
      <desc id={`${id}-desc`}>{summary}</desc>
      <rect width={width} height={height} fill={theme.surface} />
      {/* The goal line: the one decorative flourish, marking the title. */}
      <rect x={padding} y={padding - 6} width={36} height={4} rx={2} fill={theme.rule} />
      <text
        fill={theme.ink}
        fontFamily={theme.fontDisplay}
        fontWeight={800}
        fontSize={header.titleSize}
      >
        {header.titleLines.map((line, i) => (
          <tspan
            key={i}
            x={padding}
            y={titleTop + header.titleSize * 0.8 + i * header.titleSize * 1.02}
          >
            {line}
          </tspan>
        ))}
      </text>
      <text fill={theme.ink2} fontSize={header.subtitleSize}>
        {header.subtitleLines.map((line, i) => (
          <tspan key={i} x={padding} y={subtitleTop + header.subtitleSize * (1.1 + i * 1.45)}>
            {line}
          </tspan>
        ))}
      </text>
      {children}
      <line
        x1={padding}
        x2={width - padding}
        y1={height - FOOTER_HEIGHT + 8}
        y2={height - FOOTER_HEIGHT + 8}
        stroke={theme.grid}
      />
      <text x={padding} y={height - 18} fill={theme.ink2} fontSize={13}>
        {credit}
      </text>
      <text
        x={width - padding}
        y={height - 17}
        fill={theme.ink}
        fontSize={17}
        fontFamily={theme.fontDisplay}
        fontWeight={800}
        textAnchor="end"
      >
        iceplot
      </text>
    </svg>
  );
}
