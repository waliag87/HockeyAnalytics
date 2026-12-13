import {
  embeddedFontCss,
  exportScale,
  serializeSvg,
  slugify,
  svgToPng,
  tableToCsv,
} from './exportChart';

it('slugifies titles, stripping accents and punctuation', () => {
  expect(slugify('Tim Stützle, 2026–27 (5-on-5)')).toBe('tim-stutzle-2026-27-5-on-5');
  expect(slugify('!!!')).toBe('chart');
});

it('serializes a standalone SVG with fonts and without interactive overlays', () => {
  document.body.innerHTML =
    '<svg viewBox="0 0 640 360" class="x" style="width:100%"><title>T</title><rect width="10" height="10"/><g data-export="exclude"><circle r="4"/></g></svg>';
  const svg = document.querySelector('svg')!;
  const text = serializeSvg(svg, '@font-face{}');
  expect(text.startsWith('<?xml')).toBe(true);
  expect(text).toContain('xmlns="http://www.w3.org/2000/svg"');
  expect(text).toContain('width="640"');
  expect(text).toContain('height="360"');
  expect(text).toContain('<style>@font-face{}</style>');
  expect(text).not.toContain('circle');
  expect(text).not.toContain('class=');
  // The on-screen chart is untouched.
  expect(svg.querySelector('circle')).not.toBeNull();
});

it('exports at least 1600 px wide and never below 2x', () => {
  expect(exportScale(400)).toBe(4);
  expect(exportScale(1200)).toBe(2);
  expect(exportScale(0)).toBe(1600);
});

describe('svgToPng', () => {
  const revoke = vi.fn();
  beforeEach(() => {
    Object.assign(URL, { createObjectURL: vi.fn(() => 'blob:svg'), revokeObjectURL: revoke });
    HTMLImageElement.prototype.decode = () => Promise.resolve();
  });
  afterEach(() => vi.restoreAllMocks());

  it('draws the SVG onto a canvas at the requested scale', async () => {
    const drawImage = vi.fn();
    let size = { width: 0, height: 0 };
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(function (
      this: HTMLCanvasElement,
    ) {
      size = { width: this.width, height: this.height };
      return { drawImage } as unknown as CanvasRenderingContext2D;
    });
    vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation((callback) =>
      callback(new Blob(['png'], { type: 'image/png' })),
    );
    const blob = await svgToPng('<svg/>', 400, 300, 2.5);
    expect(blob.type).toBe('image/png');
    expect(size).toEqual({ width: 1000, height: 750 });
    expect(drawImage).toHaveBeenCalledWith(expect.any(HTMLImageElement), 0, 0, 1000, 750);
    expect(revoke).toHaveBeenCalledWith('blob:svg');
  });

  it('reports browsers without a canvas or PNG encoder', async () => {
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    await expect(svgToPng('<svg/>', 10, 10, 2)).rejects.toThrow(
      'Canvas is not available in this browser.',
    );
    getContext.mockReturnValue({ drawImage: vi.fn() } as unknown as CanvasRenderingContext2D);
    vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation((callback) =>
      callback(null),
    );
    await expect(svgToPng('<svg/>', 10, 10, 2)).rejects.toThrow('PNG encoding failed.');
  });
});

it('embeds no fonts (rather than failing the export) when fonts cannot be fetched', async () => {
  vi.spyOn(globalThis, 'fetch').mockRejectedValue(new Error('offline'));
  await expect(embeddedFontCss()).resolves.toBe('');
  vi.restoreAllMocks();
});

it('writes tables as CSV that spreadsheets read as numbers', () => {
  const table = document.createElement('table');
  table.innerHTML =
    '<tr><th>Team</th><th>GSAx</th></tr><tr><th>Say "hi"</th><td>\u22121.5</td></tr>';
  expect(tableToCsv(table)).toBe('"Team","GSAx"\r\n"Say ""hi""","-1.5"');
});
