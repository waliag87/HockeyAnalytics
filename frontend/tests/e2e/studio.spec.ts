import { readFile } from 'node:fs/promises';
import { expect, test, type Page } from '@playwright/test';
import { settled } from './fixtures';

/** On phones the chart editor is a bottom sheet behind an "Edit chart" button. */
async function openEditor(page: Page) {
  const edit = page.getByRole('button', { name: 'Edit chart' });
  if (await edit.isVisible()) {
    await edit.click();
    await expect(page.getByRole('button', { name: 'Done' })).toBeFocused();
  }
}

async function closeEditor(page: Page) {
  const done = page.getByRole('button', { name: 'Done' });
  if (await done.isVisible()) {
    await page.keyboard.press('Escape');
    await expect(page.getByRole('button', { name: 'Edit chart' })).toBeFocused();
  }
}

test('the home page plots every team from live data', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Chart any NHL player or team in under a minute.',
  );
  const chart = page.getByRole('img', { name: /Who controls play at 5-on-5/ });
  await expect(chart).toHaveAccessibleDescription(/^32 points\./);
  await page
    .getByRole('region', { name: 'Start from a template' })
    .getByRole('link', { name: /Player card/ })
    .click();
  await expect(page).toHaveURL(/\/studio\/card\?season=\d{4}&sit=5v5&player=\d+/);
  await expect(page).toHaveTitle(/percentile card \| Iceplot/);
});

test('start from a template and change anything', async ({ page }) => {
  await page.goto('/make');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Make a chart');
  await page.getByRole('link', { name: /Who controls play/ }).click();
  await settled(page);
  await expect(page).toHaveURL(/\/make\?chart=scatter&entity=teams/);
  await expect(
    page.getByRole('img', { name: 'Expected goals for vs against per 60' }),
  ).toHaveAccessibleDescription(/^32 points\./);
  await openEditor(page);
  await page.locator('label', { hasText: 'Bars' }).click();
  await expect(page).toHaveURL(/chart=bar/);
  await expect(page.getByRole('img', { name: /leaders$/ })).toBeVisible();
  await page.getByRole('combobox', { name: 'Metric' }).selectOption('gsax');
  await expect(page.getByRole('img', { name: /saved above expected leaders/i })).toBeVisible();
  await closeEditor(page);
  await page.getByRole('tab', { name: 'Data' }).click();
  await expect(page.getByRole('table').getByRole('row')).toHaveCount(33);
});

test('plot a formula metric across skaters', async ({ page }) => {
  await page.goto('/make?chart=distribution&entity=skaters&metric=points_per60');
  await settled(page);
  await openEditor(page);
  await page.getByRole('button', { name: 'Combine two metrics for metric' }).click();
  await page.getByRole('combobox', { name: 'Second metric' }).selectOption('goals_per60');
  await page.locator('label', { hasText: 'minus' }).click();
  await page.getByRole('button', { name: 'Use formula' }).click();
  await expect(page).toHaveURL(/metric=sub:points_per60:goals_per60/);
  await expect(page.getByRole('img', { name: /P\/60 − G\/60|across all skaters/ })).toBeVisible();
});

test('export the builder chart at its artboard size', async ({ page }) => {
  await page.goto('/make?chart=scatter&entity=teams&x=xgf_per60&y=xga_per60');
  await settled(page);
  await page.getByRole('button', { name: 'Download' }).click();
  const [png] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: /PNG image/ }).click(),
  ]);
  expect(png.suggestedFilename()).toBe('expected-goals-for-vs-against-per-60-1600x900.png');
  const bytes = await readFile(await png.path());
  expect(bytes.readUInt32BE(16)).toBe(1600);
  expect(bytes.readUInt32BE(20)).toBe(900);
  await page.getByRole('button', { name: 'Download' }).click();
  const [csv] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: /CSV data/ }).click(),
  ]);
  expect((await readFile(await csv.path(), 'utf8')).split('\r\n')).toHaveLength(33);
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

  await page.getByRole('button', { name: 'Download' }).click();
  const [png] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: /PNG image/ }).click(),
  ]);
  expect(png.suggestedFilename()).toMatch(/^cale-makar-\d{4}-\d{2}-5v5-\d+x\d+\.png$/);
  const pngBytes = await readFile(await png.path());
  expect(pngBytes.subarray(1, 4).toString()).toBe('PNG');
  expect(pngBytes.readUInt32BE(16)).toBeGreaterThanOrEqual(1600); // width from the IHDR chunk
  await expect(page.getByRole('status').filter({ hasText: 'Downloaded' })).toHaveText(
    /Downloaded cale-makar/,
  );

  await page.getByRole('button', { name: 'Download' }).click();
  const [svg] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: /SVG vector/ }).click(),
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
  await page.getByRole('tab', { name: 'Data' }).click();
  await expect(page.getByRole('columnheader', { name: 'Tim Stützle percentile' })).toBeVisible();
});

test('read and focus scatter points with the keyboard', async ({ page, isMobile }) => {
  test.skip(isMobile, 'Keyboard navigation is a desktop concern.');
  await page.goto('/make?chart=scatter&entity=teams&x=xgf_per60&y=xga_per60');
  await settled(page);
  const chart = page.getByRole('application', { name: /Interactive points/ });
  await chart.focus();
  await page.keyboard.press('ArrowRight');
  const status = chart.getByRole('status');
  await expect(status).toHaveText(/xGF\/60 [\d.]+ \(\d+(st|nd|rd|th) percentile\)/);
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/picks=[A-Z]{3}/);
  await expect(status).toHaveText(/Highlighted\./);
});

test('old studio links open the same chart in the builder', async ({ page }) => {
  await page.goto('/studio/leaderboard?season=2024&sit=5v5&team=EDM&metric=goals_per60');
  await expect(page).toHaveURL(
    /\/make\?chart=bar&entity=skaters&season=2024&sit=5v5&teams=EDM&metric=goals_per60/,
  );
  await expect(page.getByRole('img', { name: 'Goals per 60 leaders' })).toHaveAccessibleDescription(
    /Connor McDavid|Leon Draisaitl|Zach Hyman/,
  );
  await page.goto('/studio/scatter?entity=skaters&pos=D');
  await expect(page).toHaveURL(/\/make\?chart=scatter&entity=skaters&.*pos=D/);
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
