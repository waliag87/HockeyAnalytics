import type { BuilderChart } from './spec';

export type IconKind = BuilderChart | 'card' | 'compare';

/**
 * Small pictures of each chart type. They use currentColor for structure and one
 * accent (the red line) for the subject, the way the charts themselves do.
 */
export function ChartIcon({ kind }: { kind: IconKind }) {
  const accent = 'var(--redline)';
  const quiet = 'currentColor';
  const body = (() => {
    switch (kind) {
      case 'scatter':
        return (
          <>
            {[
              [10, 30],
              [16, 24],
              [20, 28],
              [24, 18],
              [30, 22],
              [34, 14],
              [14, 34],
              [27, 27],
            ].map(([x, y]) => (
              <circle key={`${x}-${y}`} cx={x} cy={y} r={2.4} fill={quiet} opacity={0.45} />
            ))}
            <circle cx={40} cy={10} r={3.6} fill={accent} />
          </>
        );
      case 'bar':
        return [30, 25, 21, 16, 12].map((w, i) => (
          <rect
            key={w}
            x={6}
            y={6 + i * 7}
            width={w + 8}
            height={4.5}
            rx={2}
            fill={i === 1 ? accent : quiet}
            opacity={i === 1 ? 1 : 0.45}
          />
        ));
      case 'distribution':
        return (
          <>
            {[
              [10, 24],
              [15, 24],
              [15, 19],
              [20, 24],
              [20, 19],
              [20, 29],
              [25, 24],
              [25, 19],
              [25, 29],
              [30, 24],
              [30, 19],
              [35, 24],
            ].map(([x, y]) => (
              <circle key={`${x}-${y}`} cx={x} cy={y} r={2.2} fill={quiet} opacity={0.45} />
            ))}
            <circle cx={41} cy={24} r={3.2} fill={accent} />
            <line x1={22.5} x2={22.5} y1={12} y2={36} stroke={quiet} strokeDasharray="2 2" />
          </>
        );
      case 'trend':
        return (
          <>
            <path
              d="M6 30 L16 26 L26 28 L36 20 L44 22"
              fill="none"
              stroke={quiet}
              strokeWidth={2}
              opacity={0.45}
            />
            <path
              d="M6 34 L16 24 L26 18 L36 12 L44 8"
              fill="none"
              stroke={accent}
              strokeWidth={2.4}
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </>
        );
      case 'heatmap':
        return [0, 1, 2, 3].flatMap((r) =>
          [0, 1, 2, 3, 4].map((c) => (
            <rect
              key={`${r}-${c}`}
              x={6 + c * 8}
              y={7 + r * 8}
              width={7}
              height={7}
              rx={1.5}
              fill={(r + c) % 3 === 0 ? accent : quiet}
              opacity={(r + c) % 3 === 0 ? 0.85 : 0.2 + ((r * 5 + c) % 4) * 0.12}
            />
          )),
        );
      case 'card':
        return [26, 34, 14, 22, 30].map((w, i) => (
          <g key={w}>
            <rect x={6} y={7 + i * 7} width={36} height={4} rx={2} fill={quiet} opacity={0.15} />
            <rect
              x={6}
              y={7 + i * 7}
              width={w}
              height={4}
              rx={2}
              fill={w > 25 ? accent : quiet}
              opacity={w > 25 ? 1 : 0.5}
            />
          </g>
        ));
      case 'compare':
        return [0, 1, 2, 3].map((i) => (
          <g key={i}>
            <line x1={6} x2={42} y1={10 + i * 8} y2={10 + i * 8} stroke={quiet} opacity={0.2} />
            <circle cx={14 + ((i * 9) % 22)} cy={10 + i * 8} r={2.8} fill={quiet} opacity={0.5} />
            <rect
              x={26 + ((i * 5) % 14)}
              y={7.5 + i * 8}
              width={5}
              height={5}
              rx={1}
              fill={accent}
            />
          </g>
        ));
    }
  })();
  return (
    <svg viewBox="0 0 48 44" aria-hidden="true" focusable="false">
      {body}
    </svg>
  );
}
