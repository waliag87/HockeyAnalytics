import { contrastRatio, luminance, percentileScale, readableInk, textSafe } from './color';

describe('contrastRatio', () => {
  it('matches the WCAG reference values', () => {
    expect(contrastRatio('#000000', '#ffffff')).toBeCloseTo(21, 5);
    expect(contrastRatio('#ffffff', '#ffffff')).toBeCloseTo(1, 5);
    expect(contrastRatio('#777777', '#ffffff')).toBeCloseTo(4.48, 2);
  });

  it('is symmetric', () => {
    expect(contrastRatio('#1b4fb8', '#eef3f7')).toBeCloseTo(
      contrastRatio('#eef3f7', '#1b4fb8'),
      10,
    );
  });

  it('rejects malformed colours', () => {
    expect(() => luminance('red')).toThrow(/#rrggbb/);
    expect(() => luminance('#fff')).toThrow();
  });
});

describe('readableInk', () => {
  it('chooses the higher-contrast ink', () => {
    expect(readableInk('#ffffff', '#000000', '#ffffff')).toBe('#000000');
    expect(readableInk('#0b1828', '#000000', '#ffffff')).toBe('#ffffff');
  });
});

describe('percentileScale', () => {
  const scale = percentileScale(['#0000ff', '#8080ff', '#808080', '#ff8080', '#ff0000']);
  it('hits the stops exactly and clamps outside 0–100', () => {
    expect(scale(0)).toBe('rgb(0, 0, 255)');
    expect(scale(50)).toBe('rgb(128, 128, 128)');
    expect(scale(100)).toBe('rgb(255, 0, 0)');
    expect(scale(150)).toBe('rgb(255, 0, 0)');
    expect(scale(-5)).toBe('rgb(0, 0, 255)');
  });
});

describe('textSafe', () => {
  it('keeps a colour that already reads on the surface', () => {
    expect(textSafe('#1b4fb8', '#ffffff', '#0d1b2a')).toBe('#1b4fb8');
  });

  it('darkens a pale colour toward the ink until it reaches 4.5:1', () => {
    const safe = textSafe('#00c2a8', '#ffffff', '#0d1b2a');
    expect(safe).not.toBe('#00c2a8');
    expect(contrastRatio(safe, '#ffffff')).toBeGreaterThanOrEqual(4.5);
  });
});
