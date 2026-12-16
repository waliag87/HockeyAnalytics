import { expect, test } from '@playwright/test';
import { atGoogle, expectAccessible, settled, signIn, uniqueGoogleAccount } from './fixtures';

test('signing in with Google sets a hardened session cookie', async ({ page, context }) => {
  const account = await signIn(page);
  await expect(page).toHaveURL(/\/my-charts$/);
  await expect(page.getByRole('heading', { name: 'No saved charts yet' })).toBeVisible();
  const cookies = (await context.cookies()).filter((c) => c.domain === '127.0.0.1');
  const session = cookies.find((c) => c.name.endsWith('iceplot_session'));
  expect(session).toMatchObject({
    name: '__Host-iceplot_session',
    httpOnly: true,
    secure: true,
    sameSite: 'Lax',
    path: '/',
  });
  // The sign-in attempt's cookie is gone once it has been used.
  expect(cookies.find((c) => c.name.endsWith('iceplot_signin'))).toBeUndefined();
  // The token is unreadable from page scripts.
  expect(await page.evaluate(() => document.cookie)).not.toContain('iceplot_session');

  await page.goto('/account');
  const main = page.getByRole('main');
  await expect(main.getByText(account.email, { exact: true })).toBeVisible();
  await expect(main.getByText(account.name, { exact: true })).toBeVisible();
  await expectAccessible(page);
});

test('save a chart, find it in My charts, rename it, reopen it and delete it', async ({ page }) => {
  await signIn(page);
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

test('signed out, saving leads through Google and back to the same chart', async ({
  page,
  context,
}) => {
  await atGoogle(context, uniqueGoogleAccount('Chart Saver'));
  await page.goto('/make?chart=scatter&entity=teams');
  await settled(page);
  const chartUrl = page.url();
  await page.getByRole('link', { name: 'Sign in to save' }).click();
  await expect(page).toHaveURL(/\/sign-in\?next=/);
  await page.getByRole('link', { name: 'Sign in with Google' }).click();
  await expect(page).toHaveURL(chartUrl);
  await settled(page);
  await expect(page.getByRole('link', { name: 'Chart Saver, account settings' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeVisible();
});

test('the same Google account returns to its charts, with its new email address', async ({
  page,
}) => {
  const account = await signIn(page);
  await page.goto('/make?chart=bar&metric=goals_per60');
  await settled(page);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('status').filter({ hasText: 'to My charts.' })).toBeVisible();
  await page.goto('/account');
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(
    page.getByRole('banner').getByRole('link', { name: 'Sign in', exact: true }),
  ).toBeVisible();

  const moved = { ...account, email: `moved.${account.email}`, name: 'Ice Fan Again' };
  await signIn(page, moved);
  await expect(page.getByRole('list', { name: 'Saved charts' }).getByRole('listitem')).toHaveCount(
    1,
  );
  await page.goto('/account');
  await expect(page.getByRole('main').getByText(moved.email, { exact: true })).toBeVisible();
});

test('cancelling at Google comes back to sign-in with an explanation', async ({
  page,
  context,
}) => {
  await atGoogle(context, 'deny');
  await page.goto('/sign-in?next=%2Fmethodology');
  await page.getByRole('link', { name: 'Sign in with Google' }).click();
  await expect(page).toHaveURL(/\/sign-in\?error=cancelled&next=%2Fmethodology$/);
  const alert = page.getByRole('alert');
  await expect(alert).toContainText('Signing in was cancelled');
  await expect(alert).toBeFocused();
  await expect(
    page.getByRole('banner').getByRole('link', { name: 'Sign in', exact: true }),
  ).toBeVisible();
  await expectAccessible(page);

  // Trying again, and going through this time, still ends where the person was going.
  await atGoogle(context, uniqueGoogleAccount());
  await page.getByRole('link', { name: 'Sign in with Google' }).click();
  await expect(page).toHaveURL(/\/methodology$/);
});

test('a callback cannot be replayed', async ({ page }) => {
  let callback = '';
  page.on('request', (request) => {
    if (request.url().includes('/api/v1/auth/google/callback')) callback = request.url();
  });
  await signIn(page);
  expect(callback).toContain('code=');
  await page.goto('/account');
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(
    page.getByRole('banner').getByRole('link', { name: 'Sign in', exact: true }),
  ).toBeVisible();

  await page.goto(callback);
  await expect(page).toHaveURL(/\/sign-in\?error=failed$/);
  await expect(page.getByRole('alert')).toContainText('didn’t work');
  await expect(
    page.getByRole('banner').getByRole('link', { name: 'Sign in', exact: true }),
  ).toBeVisible();
});

test('the old sign-up page leads to sign-in', async ({ page }) => {
  await page.goto('/create-account?next=%2Fmy-charts');
  await expect(page).toHaveURL(/\/sign-in\?next=%2Fmy-charts$/);
  await expect(page.getByRole('link', { name: 'Sign in with Google' })).toBeVisible();
  const register = await page.request.post('/api/v1/auth/register', {
    data: { username: 'someone', password: 'goals are good' },
  });
  expect(register.status()).toBe(404);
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

test('delete the account and its charts', async ({ page }) => {
  const account = await signIn(page);
  await page.goto('/make?chart=bar&metric=goals_per60');
  await settled(page);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('status').filter({ hasText: 'to My charts.' })).toBeVisible();

  await page.goto('/account');
  const remove = page.getByRole('region', { name: 'Delete account' });
  await remove.getByRole('button', { name: 'Delete account and charts' }).click();
  await expectAccessible(page);
  await remove.getByRole('button', { name: 'Yes, delete my account and charts' }).click();
  await expect(page).toHaveURL(/\/$/);
  await expect(
    page.getByRole('banner').getByRole('link', { name: 'Sign in', exact: true }),
  ).toBeVisible();

  // Signing in with the same Google account starts a new, empty account.
  await signIn(page, account);
  await expect(page.getByRole('heading', { name: 'No saved charts yet' })).toBeVisible();
});
