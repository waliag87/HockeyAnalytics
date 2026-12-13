/**
 * Chart export. Charts are drawn as SVG with literal colours, so exporting is a matter
 * of embedding the web fonts (as data URLs) and, for PNG, rasterising on a canvas.
 */
import displayFontUrl from '@fontsource/big-shoulders-display/files/big-shoulders-display-latin-800-normal.woff2?url';
import chart500Url from '@fontsource/barlow-semi-condensed/files/barlow-semi-condensed-latin-500-normal.woff2?url';
import chart600Url from '@fontsource/barlow-semi-condensed/files/barlow-semi-condensed-latin-600-normal.woff2?url';
import chart700Url from '@fontsource/barlow-semi-condensed/files/barlow-semi-condensed-latin-700-normal.woff2?url';

const SVG_NS = 'http://www.w3.org/2000/svg';

/** A filesystem-friendly name: "Connor McDavid, 2026–27" → "connor-mcdavid-2026-27". */
export function slugify(text: string): string {
  return (
    text
      .normalize('NFD')
      .replace(/\p{Diacritic}/gu, '')
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 80) || 'chart'
  );
}

async function toDataUrl(url: string): Promise<string> {
  const blob = await (await fetch(url)).blob();
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () =>
      typeof reader.result === 'string'
        ? resolve(reader.result)
        : reject(new Error('Could not read font file'));
    reader.onerror = () => reject(new Error('Could not read font file'));
    reader.readAsDataURL(blob);
  });
}

let fontCss: Promise<string> | null = null;

/** @font-face rules with embedded fonts, fetched once per page. */
export function embeddedFontCss(): Promise<string> {
  const chart = [
    [500, chart500Url],
    [600, chart600Url],
    [700, chart700Url],
  ] as const;
  fontCss ??= Promise.all([toDataUrl(displayFontUrl), ...chart.map(([, url]) => toDataUrl(url))])
    .then(
      ([display, ...weights]) =>
        `@font-face{font-family:'Big Shoulders Display';font-weight:800;src:url(${display}) format('woff2')}` +
        chart
          .map(
            ([weight], i) =>
              `@font-face{font-family:'Barlow Semi Condensed';font-weight:${weight};src:url(${weights[i]}) format('woff2')}`,
          )
          .join(''),
    )
    .catch(() => {
      fontCss = null;
      return '';
    });
  return fontCss;
}

/** Serializes an on-screen chart into a standalone SVG document. */
export function serializeSvg(svg: SVGSVGElement, css: string): string {
  const clone = svg.cloneNode(true) as SVGSVGElement;
  const [, , width = '0', height = '0'] = (svg.getAttribute('viewBox') ?? '').split(/\s+/);
  clone.setAttribute('xmlns', SVG_NS);
  clone.setAttribute('width', width);
  clone.setAttribute('height', height);
  clone.removeAttribute('class');
  clone.removeAttribute('style');
  clone.querySelectorAll('[data-export="exclude"]').forEach((node) => node.remove());
  if (css) {
    const style = document.createElementNS(SVG_NS, 'style');
    style.textContent = css;
    clone.insertBefore(style, clone.firstChild);
  }
  return `<?xml version="1.0" encoding="UTF-8"?>\n${new XMLSerializer().serializeToString(clone)}`;
}

/** Rasterises an SVG document at `scale`× its intrinsic size. */
export async function svgToPng(
  svgText: string,
  width: number,
  height: number,
  scale: number,
): Promise<Blob> {
  const url = URL.createObjectURL(new Blob([svgText], { type: 'image/svg+xml' }));
  try {
    const image = new Image();
    image.decoding = 'async';
    image.src = url;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const context = canvas.getContext('2d');
    if (!context) throw new Error('Canvas is not available in this browser.');
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    return await new Promise<Blob>((resolve, reject) =>
      canvas.toBlob(
        (blob) => (blob ? resolve(blob) : reject(new Error('PNG encoding failed.'))),
        'image/png',
      ),
    );
  } finally {
    URL.revokeObjectURL(url);
  }
}

export function downloadBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** Pixel scale for PNG export: at least 2×, and at least 1600 px wide. */
export function exportScale(width: number): number {
  return Math.max(2, Math.ceil(1600 / Math.max(width, 1)));
}

/** Rows of a rendered HTML table as CSV, quoting every cell. */
export function tableToCsv(table: HTMLTableElement): string {
  // Spreadsheets read the ASCII hyphen as a minus sign, not the typographic U+2212.
  const quote = (text: string) =>
    `"${text.replaceAll('"', '""').replaceAll('\u2212', '-').trim()}"`;
  return [...table.querySelectorAll('tr')]
    .map((row) => [...row.querySelectorAll('th, td')].map((c) => quote(c.textContent)).join(','))
    .join('\r\n');
}
