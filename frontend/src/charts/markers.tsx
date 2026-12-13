import type { MarkerShape } from './shapes';

interface MarkerProps {
  shape: MarkerShape;
  x: number;
  y: number;
  size: number;
  fill: string;
  ring: string;
  opacity?: number;
}

export function Marker({ shape, x, y, size, fill, ring, opacity }: MarkerProps) {
  const r = size / 2;
  const common = { fill, stroke: ring, strokeWidth: 2, fillOpacity: opacity };
  switch (shape) {
    case 'circle':
      return <circle cx={x} cy={y} r={r} {...common} />;
    case 'square':
      return (
        <rect x={x - r * 0.9} y={y - r * 0.9} width={r * 1.8} height={r * 1.8} rx={2} {...common} />
      );
    case 'diamond':
      return (
        <path
          d={`M${x} ${y - r * 1.2} L${x + r * 1.2} ${y} L${x} ${y + r * 1.2} L${x - r * 1.2} ${y} Z`}
          {...common}
        />
      );
    case 'triangle':
      return (
        <path
          d={`M${x} ${y - r * 1.25} L${x + r * 1.2} ${y + r * 0.85} L${x - r * 1.2} ${y + r * 0.85} Z`}
          {...common}
        />
      );
  }
}
