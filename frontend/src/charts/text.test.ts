import { headerLayout } from './header';
import { textWidth, truncate, wrapLines } from './text';

it('estimates text width from glyph averages', () => {
  expect(textWidth('abcd', 10)).toBeCloseTo(20.8);
  expect(textWidth('abcd', 10, 'display')).toBeCloseTo(18.8);
});

it('wraps words greedily without splitting them', () => {
  expect(wrapLines('one two three four', 50, 10)).toEqual(['one two', 'three', 'four']);
  expect(wrapLines('supercalifragilistic', 20, 10)).toEqual(['supercalifragilistic']);
  expect(wrapLines('   ', 100, 10)).toEqual([]);
});

it('truncates with an ellipsis only when needed', () => {
  expect(truncate('Short', 100, 10)).toBe('Short');
  expect(truncate('A much longer label than fits', 60, 10)).toBe('A much lon…');
});

it('lays out a taller header on narrow screens', () => {
  const wide = headerLayout(1000, 'Connor McDavid', ['Edmonton Oilers centre']);
  const narrow = headerLayout(320, 'Connor McDavid and a very long title indeed', [
    'Edmonton Oilers centre, 2026–27 regular season, 5-on-5',
  ]);
  expect(wide.titleLines).toHaveLength(1);
  expect(narrow.titleLines.length).toBeGreaterThan(1);
  expect(narrow.padding).toBeLessThan(wide.padding);
});
