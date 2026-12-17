import { expect, test } from '@playwright/test';

test.use({ deviceScaleFactor: 2, viewport: { width: 960, height: 640 } });

test('Reduced Motion uses a high-resolution still for the selected native preset', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/visualizer-proof.html?lyrics=timed');
  await page.getByRole('button', { name: 'Open visualizer' }).click();

  const still = page.locator('.visualizer-still');
  const picker = page.getByRole('button', { name: 'Choose visualizer' });
  for (const [name, id] of [['boxes', 'boxes'], ['oil puddle', 'oil-puddle']]) {
    if (name !== 'boxes') {
      await page.mouse.move(400, 100);
      await picker.click();
      await page.getByRole('menuitemradio', { name, exact: true }).click();
    }
    await expect(still).toHaveAttribute('src', new RegExp(`/stills/${id}\\.webp$`));
    await expect.poll(() => still.evaluate((img: HTMLImageElement) =>
      Math.min(
        img.naturalWidth / img.clientWidth,
        img.naturalHeight / img.clientHeight,
      ),
    )).toBeGreaterThanOrEqual(2);
  }

  await page.mouse.move(400, 100);
  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Pause', exact: true })).toBeVisible();
  await expect(still).toHaveAttribute('src', /\/stills\/oil-puddle\.webp$/);

  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await expect(still).toHaveCount(0);
});
