import AxeBuilder from '@axe-core/playwright';
import { expect, type BrowserContext, type Page } from '@playwright/test';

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
  '/sign-in?error=failed',
  '/my-charts',
  '/account',
] as const;

/** The stand-in Google, as the browser reaches it (see playwright.config.ts). */
const OIDC_URL = `http://localhost:${process.env.E2E_OIDC_PORT ?? '4179'}`;

export interface GoogleAccount {
  sub: string;
  email: string;
  name: string;
}

/** A Google account no other test (or earlier run) has used. */
export function uniqueGoogleAccount(name = 'Ice Fan'): GoogleAccount {
  const id = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
  return { sub: `e2e-${id}`, email: `fan.${id}@example.com`, name };
}

/** Chooses who the stand-in Google signs in next in this browser, or that they cancel. */
export async function atGoogle(context: BrowserContext, who: GoogleAccount | 'deny') {
  await context.addCookies([
    {
      name: 'e2e_google',
      value: encodeURIComponent(who === 'deny' ? 'deny' : JSON.stringify(who)),
      url: OIDC_URL,
    },
  ]);
}

/**
 * Signs in through the real redirect flow: the sign-in page's Google button, the
 * stand-in Google, and back. Waits until the header shows the account.
 */
export async function signIn(
  page: Page,
  account: GoogleAccount = uniqueGoogleAccount(),
): Promise<GoogleAccount> {
  await atGoogle(page.context(), account);
  await page.goto('/sign-in');
  await page.getByRole('link', { name: 'Sign in with Google' }).click();
  await expect(page.getByRole('link', { name: `${account.name}, account settings` })).toBeVisible();
  return account;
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
