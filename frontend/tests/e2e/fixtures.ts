import AxeBuilder from '@axe-core/playwright';
import { expect, type Page } from '@playwright/test';

export const PAGES = [
  '/',
  '/studio/card',
  '/studio/compare',
  '/make',
  '/make?chart=scatter&entity=teams',
  '/make?chart=bar',
  '/make?chart=distribution',
  '/make?chart=trend&entity=teams',
  '/make?chart=heatmap',
  '/methodology',
  '/sign-in',
  '/create-account',
  '/my-charts',
  '/account',
] as const;

/** A username no other test (or earlier run) has used. */
export function uniqueUsername(prefix = 'fan'): string {
  return `${prefix}_${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
}

/** Creates an account through the UI and waits until it is signed in. */
export async function createAccount(page: Page, username = uniqueUsername()): Promise<string> {
  await page.goto('/create-account');
  await page.getByLabel('Username').fill(username);
  await page.getByLabel('Password', { exact: true }).fill('goals are good');
  await page.getByRole('button', { name: 'Create account' }).click();
  await expect(page.getByRole('link', { name: `${username}, account settings` })).toBeVisible();
  return username;
}

/** Waits until a page has finished loading its chart (or has no chart). */
export async function settled(page: Page): Promise<void> {
  await page.waitForLoadState('networkidle');
  await expect(page.getByRole('status').filter({ hasText: /^Loading/ })).toHaveCount(0);
}

/** A full WCAG 2.2 AA axe scan, colour contrast included. */
export async function expectAccessible(page: Page): Promise<void> {
  const results = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .analyze();
  const summary = results.violations.map(
    (v) =>
      `${v.id} (${v.impact ?? 'n/a'}): ${v.help}\n  ${v.nodes.map((n) => n.target.join(' ')).join('\n  ')}`,
  );
  expect(summary).toEqual([]);
}
