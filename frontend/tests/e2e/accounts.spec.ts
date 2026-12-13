import { expect, test } from '@playwright/test';
import { createAccount, expectAccessible, settled, uniqueUsername } from './fixtures';

test('signing up sets a hardened session cookie', async ({ page, context }) => {
  await createAccount(page);
  await expect(page).toHaveURL(/\/my-charts$/);
  await expect(page.getByRole('heading', { name: 'No saved charts yet' })).toBeVisible();
  const cookies = await context.cookies();
  const session = cookies.find((c) => c.name.endsWith('iceplot_session'));
  expect(session).toMatchObject({
    name: '__Host-iceplot_session',
    httpOnly: true,
    secure: true,
    sameSite: 'Lax',
    path: '/',
  });
  // The token is unreadable from page scripts.
  expect(await page.evaluate(() => document.cookie)).not.toContain('iceplot_session');
});

test('save a chart, find it in My charts, rename it, reopen it and delete it', async ({ page }) => {
  await createAccount(page);
  await page.goto('/make?chart=bar&metric=goals_per60');
  await settled(page);
  const studioUrl = page.url();
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('status').filter({ hasText: 'to My charts.' })).toBeVisible();
  await page.getByRole('link', { name: 'View My charts' }).click();

  const list = page.getByRole('list', { name: 'Saved charts' });
  await expect(list.getByRole('listitem')).toHaveCount(1);
  await expect(list).toContainText('Chart builder, saved');
  await expectAccessible(page);

  await list.getByRole('button', { name: /^Rename / }).click();
  const name = page.getByLabel(/^New name for/);
  await name.fill('My goal leaders');
  await name.press('Enter');
  await expect(list.getByRole('link', { name: 'My goal leaders' })).toBeVisible();
  await expect(list.getByRole('button', { name: 'Rename My goal leaders' })).toBeFocused();

  await list.getByRole('link', { name: 'My goal leaders' }).click();
  await settled(page);
  expect(page.url()).toBe(studioUrl);

  await page.goBack();
  await list.getByRole('button', { name: 'Delete My goal leaders' }).click();
  await page.getByRole('button', { name: 'Yes, delete “My goal leaders”' }).click();
  await expect(page.getByRole('heading', { name: 'No saved charts yet' })).toBeVisible();
});

test('signed out, saving leads through sign-in and back to the chart', async ({ page }) => {
  const username = uniqueUsername();
  await createAccount(page, username);
  await page.goto('/account');
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(page.getByRole('link', { name: 'Sign in', exact: true })).toBeVisible();

  await page.goto('/make?chart=scatter&entity=teams');
  await settled(page);
  const chartUrl = page.url();
  await page.getByRole('link', { name: 'Sign in to save' }).click();
  await expect(page).toHaveURL(/\/sign-in\?next=/);
  await page.getByLabel('Username').fill(username);
  await page.getByLabel('Password', { exact: true }).fill('goals are good');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(chartUrl);
  await settled(page);
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeVisible();
});

test('wrong passwords are refused, then rate limited', async ({ page, request }) => {
  const username = uniqueUsername();
  await createAccount(page, username);
  await page.context().clearCookies();
  await page.goto('/sign-in');
  await page.getByLabel('Username').fill(username);
  await page.getByLabel('Password', { exact: true }).fill('not the password');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('The username or password is incorrect.');
  await expect(page.getByRole('alert')).toBeFocused();

  let status = 0;
  for (let i = 0; i < 12 && status !== 429; i++) {
    const response = await request.post('/api/v1/auth/login', {
      data: { username, password: 'still not it' },
    });
    status = response.status();
  }
  expect(status).toBe(429);
});

test('the API refuses cross-site writes and offers no CORS to other origins', async ({
  request,
}) => {
  const forged = await request.post('/api/v1/charts', {
    headers: { Origin: 'https://evil.example', 'Sec-Fetch-Site': 'cross-site' },
    data: { kind: 'card', title: 'Forged', query: '' },
  });
  expect(forged.status()).toBe(403);
  const preflight = await request.fetch('/api/v1/charts', {
    method: 'OPTIONS',
    headers: { Origin: 'https://evil.example', 'Access-Control-Request-Method': 'POST' },
  });
  expect(preflight.headers()['access-control-allow-origin']).toBeUndefined();
  const me = await request.get('/api/v1/auth/me');
  expect(me.status()).toBe(401);
  expect(me.headers()['cache-control']).toBe('no-store');
});

test('change the password, then delete the account', async ({ page }) => {
  const username = await createAccount(page);
  await page.goto('/account');
  await expectAccessible(page);
  const change = page.getByRole('region', { name: 'Change password' });
  await change.getByLabel('Current password', { exact: true }).fill('goals are good');
  await change.getByLabel('New password', { exact: true }).fill('even better goals');
  await change.getByRole('button', { name: 'Change password' }).click();
  await expect(change.getByRole('status')).toHaveText(/Password changed/);

  const remove = page.getByRole('region', { name: 'Delete account' });
  await remove.getByLabel('Your password', { exact: true }).fill('even better goals');
  await remove.getByRole('button', { name: 'Delete account and charts' }).click();
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole('link', { name: 'Sign in', exact: true })).toBeVisible();

  await page.goto('/sign-in');
  await page.getByLabel('Username').fill(username);
  await page.getByLabel('Password', { exact: true }).fill('even better goals');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('The username or password is incorrect.');
});
