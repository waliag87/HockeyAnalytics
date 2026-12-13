import { expect, test } from '@playwright/test';
import { PAGES, expectAccessible, settled } from './fixtures';

for (const scheme of ['light', 'dark'] as const) {
  test.describe(`${scheme} theme`, () => {
    test.use({ colorScheme: scheme });

    for (const path of PAGES) {
      test(`${path} passes a WCAG 2.2 AA scan`, async ({ page }) => {
        await page.goto(path);
        await settled(page);
        await expectAccessible(page);
      });
    }

    test('the data table and an open search list pass too', async ({ page }) => {
      await page.goto('/studio/card');
      await settled(page);
      await page.getByRole('button', { name: 'Show data table' }).click();
      await page.getByRole('combobox', { name: 'Player' }).fill('hughes');
      await expect(page.getByRole('option').first()).toBeVisible();
      await expectAccessible(page);
    });
  });
}

test('no page scrolls sideways', async ({ page }) => {
  for (const path of PAGES) {
    await page.goto(path);
    await settled(page);
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow, path).toBeLessThanOrEqual(0);
  }
});

test('the text still reflows at 400% zoom (320 CSS px)', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto('/studio/compare');
  await settled(page);
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
});

test('keyboard users can skip to the content and see where focus is', async ({
  page,
  isMobile,
}) => {
  test.skip(isMobile, 'Keyboard navigation is a desktop concern.');
  await page.goto('/studio/leaderboard');
  await settled(page);
  await page.keyboard.press('Tab');
  const skip = page.getByRole('link', { name: 'Skip to content' });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('main')).toBeFocused();
  await page.keyboard.press('Tab');
  const outline = await page.evaluate(
    () => getComputedStyle(document.activeElement as Element).outlineStyle,
  );
  expect(outline).not.toBe('none');
});

test('motion is removed for people who ask for less', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/studio/card');
  await settled(page);
  const duration = await page.evaluate(
    () => getComputedStyle(document.querySelector('[aria-busy]') as Element).transitionDuration,
  );
  expect(parseFloat(duration)).toBeLessThan(0.05);
});
