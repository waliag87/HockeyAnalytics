import { readFile } from 'node:fs/promises';
import { expect, test } from '@playwright/test';
import { settled } from './fixtures';

test('the home page plots every team from live data', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Chart any NHL player or team in under a minute.',
  );
  const chart = page.getByRole('img', {
    name: /Expected goals against per 60 and expected goals for per 60/,
  });
  await expect(chart).toHaveAccessibleDescription(/Scatter plot of 32 points/);
  await page.getByRole('link', { name: 'Make a player card' }).click();
  await expect(page).toHaveURL(/\/studio\/card\?season=\d{4}&sit=5v5&player=\d+/);
  await expect(page).toHaveTitle(/percentile card \| Iceplot/);
});

test('build a player card, export it and share it', async ({
  page,
  browserName,
  context,
  isMobile,
}) => {
  await page.goto('/studio/card');
  await settled(page);
  const search = page.getByRole('combobox', { name: 'Player' });
  await search.fill('makar');
  await page.getByRole('option', { name: /Cale Makar/ }).click();
  const card = page.getByRole('img', { name: /^Cale Makar, \d{4}–\d{2} percentile card$/ });
  await expect(card).toBeVisible();
  await expect(card).toHaveAccessibleDescription(/Compared with \d+ defenders/);
  await expect(page).toHaveURL(/player=8480069/);

  const [png] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: 'Download PNG' }).click(),
  ]);
  expect(png.suggestedFilename()).toMatch(/^cale-makar-\d{4}-\d{2}-5v5\.png$/);
  const pngBytes = await readFile(await png.path());
  expect(pngBytes.subarray(1, 4).toString()).toBe('PNG');
  expect(pngBytes.readUInt32BE(16)).toBeGreaterThanOrEqual(1600); // width from the IHDR chunk
  await expect(page.getByRole('status').filter({ hasText: 'Downloaded' })).toHaveText(
    /Downloaded cale-makar/,
  );

  const [svg] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: 'Download SVG' }).click(),
  ]);
  const svgText = await readFile(await svg.path(), 'utf8');
  expect(svgText).toContain('@font-face');
  expect(svgText).toContain('Cale Makar');

  if (browserName === 'chromium' && !isMobile) {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await page.getByRole('button', { name: 'Copy link' }).click();
    const copied = await page.evaluate(() => navigator.clipboard.readText());
    expect(copied).toBe(page.url());

    // The link reproduces the chart for someone else.
    const other = await context.newPage();
    await other.goto(copied);
    await expect(other.getByRole('img', { name: /^Cale Makar/ })).toBeVisible();
  }
});

test('compare three players and read the table', async ({ page }) => {
  await page.goto('/studio/compare');
  await settled(page);
  await expect(
    page.getByRole('list', { name: 'Players being compared' }).getByRole('listitem'),
  ).toHaveCount(2);
  await page.getByRole('combobox', { name: 'Add a player' }).fill('stutz');
  await page.getByRole('option', { name: /Tim Stützle/ }).click();
  await expect(
    page
      .getByRole('img', { name: /, Tim Stützle, / })
      .or(page.getByRole('img', { name: /vs Tim Stützle/ })),
  ).toBeVisible();
  await expect(page.getByRole('combobox', { name: 'Add a player' })).toBeDisabled();
  await page.getByRole('button', { name: 'Show data table' }).click();
  await expect(page.getByRole('columnheader', { name: 'Tim Stützle percentile' })).toBeVisible();
});

test('read and highlight scatter points with the keyboard', async ({ page, isMobile }) => {
  test.skip(isMobile, 'Keyboard navigation is a desktop concern.');
  await page.goto('/studio/scatter');
  await settled(page);
  const chart = page.getByRole('application', { name: /Interactive points/ });
  await chart.focus();
  await page.keyboard.press('ArrowRight');
  const status = chart.getByRole('status');
  await expect(status).toHaveText(/Division\. xGF\/60 [\d.]+, \d+(st|nd|rd|th) percentile/);
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/hl=[A-Z]{3}/);
  await expect(status).toHaveText(/Highlighted\./);
});

test('switch the scatter to skaters and filter by position', async ({ page }) => {
  await page.goto('/studio/scatter');
  await settled(page);
  await page.getByRole('radio', { name: 'Skaters' }).click();
  await page.getByRole('combobox', { name: 'Positions' }).selectOption('D');
  await expect(page).toHaveURL(/entity=skaters.*pos=D/);
  await expect(
    page.getByRole('img', { name: /Expected goals against per 60/ }),
  ).toHaveAccessibleDescription(/Scatter plot of \d{2,3} points/);
});

test('leaderboards rank teams and filter skaters by team', async ({ page }) => {
  await page.goto('/studio/leaderboard?season=2024&sit=5v5');
  await settled(page);
  await page.getByRole('combobox', { name: 'Team' }).selectOption('EDM');
  await expect(
    page.getByRole('img', { name: 'Highest points per 60' }),
  ).toHaveAccessibleDescription(/First: Connor McDavid|First: Leon Draisaitl/);
  await page.getByRole('radio', { name: 'Teams' }).click();
  await expect(page.getByRole('img', { name: 'Highest expected goal share' })).toBeVisible();
  await page.getByRole('button', { name: 'Show data table' }).click();
  await expect(page.getByRole('table').getByRole('row')).toHaveCount(16);
});

test('the theme toggle persists across visits', async ({ page }) => {
  await page.goto('/methodology');
  const toggle = page.getByRole('button', { name: 'Dark theme' });
  await expect(toggle).toHaveAttribute('aria-pressed', 'false');
  await toggle.click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(page.getByRole('button', { name: 'Dark theme' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});

test('unknown pages and bad requests are handled', async ({ page, request }) => {
  await page.goto('/not-a-page');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('That page doesn’t exist');
  const bad = await request.get('/api/v1/skaters?season=2024&metrics=nope');
  expect(bad.status()).toBe(400);
  expect(bad.headers()['content-type']).toContain('application/problem+json');
});

test('the API sends security and caching headers', async ({ request }) => {
  const page = await request.get('/studio/card');
  expect(page.headers()['content-security-policy']).toContain("default-src 'self'");
  expect(page.headers()['x-content-type-options']).toBe('nosniff');
  const catalog = await request.get('/api/v1/catalog');
  const etag = catalog.headers().etag;
  expect(etag).toBeTruthy();
  const again = await request.get('/api/v1/catalog', { headers: { 'if-none-match': etag ?? '' } });
  expect(again.status()).toBe(304);
});
