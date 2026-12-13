import axe from 'axe-core';

/**
 * Runs axe against a container and fails with a readable list of violations.
 * Colour contrast is checked separately (jsdom cannot compute rendered colours);
 * see tokens.test.ts, chartTheme.test.ts and the Playwright suite.
 */
export async function expectNoAxeViolations(container: Element): Promise<void> {
  const results = await axe.run(container, {
    rules: { 'color-contrast': { enabled: false }, region: { enabled: false } },
  });
  const summary = results.violations.map(
    (v) => `${v.id}: ${v.help}\n  ${v.nodes.map((n) => n.target.join(' ')).join('\n  ')}`,
  );
  expect(summary).toEqual([]);
}
