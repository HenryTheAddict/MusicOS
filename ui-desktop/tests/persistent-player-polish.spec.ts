import { expect, test } from '@playwright/test';
import { settleAnimations } from './support/ui';

const title = 'A Midnight Detour Across the Bubblewrap Lagoon and Beyond: the Very Long Live Recording';

test.beforeEach(async ({ page }) => {
  await page.route('**/src/fixtures.ts*', async route => {
    const response = await route.fetch();
    const body = (await response.text()).replace(
      'let player = { ...emptyPlayback };',
      `tracks[0].title = ${JSON.stringify(title)}; let player = {...emptyPlayback, track:tracks[0], queue:tracks.slice(0, 2), queue_index:0, position:30, is_playing:true};`,
    );
    await route.fulfill({ response, body });
  });
});

test('the now-playing bar shares the workspace right edge as the window resizes', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/?fixture=1');
  const shell = page.locator('.adaptive-shell');
  const bar = page.getByRole('region', { name: 'Now playing', exact: true });
  const workspace = shell.locator('.page-frame');
  await expect(bar.getByRole('button', { name: 'Pause', exact: true })).toBeEnabled();

  for (const [width, layout] of [[1280, 'wide'], [1000, 'wide'], [480, 'compact']] as const) {
    await page.setViewportSize({ width, height: 800 });
    await expect(shell).toHaveAttribute('data-layout', layout);
    const [playerEdge, workspaceEdge] = await Promise.all([
      bar.evaluate(el => el.getBoundingClientRect().right),
      workspace.evaluate(el => el.getBoundingClientRect().right),
    ]);
    expect(playerEdge, `${width}px window`).toBe(workspaceEdge);
  }
});

test('wide secondary controls form a 2×2 grid across window and interface sizes', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.addInitScript(() => {
    const scale = Number(new URLSearchParams(location.search).get('scale'));
    localStorage.setItem('musicos-fixture-preferences', JSON.stringify({ interface_percent: scale }));
  });
  for (const [width, scale] of [[1280, 100], [1000, 80], [540, 80], [520, 80], [1280, 150]]) {
    await page.setViewportSize({ width, height: 800 });
    await page.goto(`/?fixture=1&scale=${scale}`);
    await expect(page.locator('.adaptive-shell')).toHaveAttribute('data-layout', 'wide');
    await expect(page.locator('.adaptive-shell')).toHaveAttribute('data-size', String(scale));
    const bar = page.getByRole('region', { name: 'Now playing', exact: true });
    const lyrics = bar.getByRole('button', { name: 'Open lyrics', exact: true });
    await expect(lyrics).toBeEnabled();
    expect((await lyrics.boundingBox())?.width, `song title at ${width}px and ${scale}%`).toBeGreaterThanOrEqual(24);
    const controls = bar.locator('.mini-controls button');
    await expect(controls).toHaveCount(4);
    const [view, audio, shuffle, repeat] = await controls.evaluateAll(buttons => buttons.map(button => {
      const { x, y, width, height } = button.getBoundingClientRect();
      return { x, y, width, height };
    }));
    expect(view.y).toBe(audio.y);
    expect(shuffle.y).toBe(repeat.y);
    expect(view.x).toBe(shuffle.x);
    expect(audio.x).toBe(repeat.x);
    expect(shuffle.y).toBeGreaterThanOrEqual(view.y + view.height);
    expect(audio.x).toBeGreaterThanOrEqual(view.x + view.width);
    const bounds = (await bar.boundingBox())!;
    for (const { x, y, width, height } of [view, audio, shuffle, repeat]) {
      expect(Math.round(width)).toBeGreaterThanOrEqual(24);
      expect(Math.round(height)).toBeGreaterThanOrEqual(24);
      expect(x + width).toBeLessThan(bounds.x + bounds.width);
      expect(y).toBeGreaterThan(bounds.y);
      expect(y + height).toBeLessThan(bounds.y + bounds.height);
    }
    if (width === 540) {
      await lyrics.click();
      await expect(page.getByRole('dialog', { name: 'Music player' })).toHaveAttribute('data-view', 'lyrics');
    }
  }
});

test('wide secondary controls are always visible and usable from the keyboard', async ({ page }) => {
  await page.goto('/?fixture=1');
  const bar = page.getByRole('region', { name: 'Now playing', exact: true });
  const pause = bar.getByRole('button', { name: 'Pause', exact: true });
  const queue = bar.getByRole('button', { name: 'Open Up next', exact: true });
  const shuffle = bar.getByRole('button', { name: 'Shuffle', exact: true });
  const repeat = bar.getByRole('button', { name: 'Repeat', exact: true });
  const controls = [queue, bar.getByRole('button', { name: /^Audio quality:/ }), shuffle, repeat];
  await expect(pause).toBeEnabled();
  await settleAnimations(page);
  await page.mouse.move(0, 0);
  await expect(shuffle).toHaveAttribute('aria-pressed', 'false');
  await expect(repeat).toHaveAttribute('aria-pressed', 'false');
  for (const button of controls) {
    await expect(button).toBeVisible();
    await expect(button).toHaveCSS('opacity', '1');
  }
  const bounds = await pause.boundingBox();
  await pause.hover();
  await expect(shuffle).toHaveCSS('opacity', '1');
  expect(await pause.boundingBox()).toEqual(bounds);

  await page.mouse.move(0, 0);
  await settleAnimations(page);
  await expect(shuffle).toHaveCSS('opacity', '1');
  await expect(repeat).toHaveCSS('opacity', '1');
  await bar.getByRole('button', { name: 'Next track', exact: true }).focus();
  for (const button of controls) {
    await page.keyboard.press('Tab');
    await expect(button).toBeFocused();
  }
  await expect(repeat).toHaveCSS('outline-style', 'solid');
  await page.keyboard.press('Enter');
  await expect(repeat).toHaveAttribute('aria-pressed', 'true');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(repeat).toHaveCSS('transition-duration', '0s');
});

test('all wide secondary controls are visible without a track', async ({ page }) => {
  await page.unroute('**/src/fixtures.ts*');
  await page.goto('/?fixture=1');
  const bar = page.getByRole('region', { name: 'Now playing', exact: true });
  await expect(bar).toContainText('Nothing playing yet');
  const shuffle = bar.getByRole('button', { name: 'Shuffle', exact: true });
  const repeat = bar.getByRole('button', { name: 'Repeat', exact: true });
  for (const button of [
    bar.getByRole('button', { name: 'Open Up next', exact: true }),
    bar.getByRole('button', { name: /^Audio quality:/ }),
    shuffle,
    repeat,
  ]) {
    await expect(button).toBeVisible();
    await expect(button).not.toHaveCSS('opacity', '0');
  }
  await expect(shuffle).toBeDisabled();
  await expect(repeat).toBeDisabled();
});

test('the compact bar fits one control row and keeps the full truncated title accessible', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 480 });
  await page.goto('/?fixture=1');
  const bar = page.getByRole('region', { name: 'Now playing', exact: true });
  const lyrics = bar.getByRole('button', { name: 'Open lyrics', exact: true });
  await expect(lyrics).toHaveAccessibleDescription(title);
  await expect(lyrics.locator('.overflow-label')).toHaveAttribute('data-overflow', 'true');

  const controls = bar.locator('.transport > button:visible, .mini-controls button');
  const rects = await controls.evaluateAll(buttons => buttons.map(button => {
    const { x, y, width, height } = button.getBoundingClientRect();
    return { x, y, width, height };
  }));
  const bounds = (await bar.boundingBox())!;
  expect(rects).toHaveLength(6);
  for (const rect of rects) {
    expect(rect.width).toBeGreaterThanOrEqual(44);
    expect(rect.height).toBeGreaterThanOrEqual(44);
    expect(rect.y).toBe(rects[0].y);
    expect(rect.x + rect.width).toBeLessThan(bounds.x + bounds.width);
  }
  await expect(bar.getByRole('button', { name: 'Shuffle', exact: true })).toHaveCSS('opacity', '1');
});

test('at 375 px the secondary row leaves room for the title and artist', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 480 });
  await page.goto('/?fixture=1');
  const bar = page.getByRole('region', { name: 'Now playing', exact: true });
  const lyrics = bar.getByRole('button', { name: 'Open lyrics', exact: true });
  const artist = bar.getByRole('button', { name: 'Velvet Static', exact: true });
  await expect(lyrics).toHaveAccessibleDescription(title);
  expect((await lyrics.boundingBox())!.width).toBeGreaterThanOrEqual(120);
  expect((await artist.boundingBox())!.width).toBeGreaterThan(0);

  const transport = (await bar.getByRole('button', { name: 'Pause', exact: true }).boundingBox())!;
  for (const button of await bar.locator('.mini-controls button').all()) {
    const bounds = (await button.boundingBox())!;
    expect(bounds.y).toBeGreaterThanOrEqual(transport.y + transport.height);
    expect(bounds.width).toBeGreaterThanOrEqual(44);
    expect(bounds.height).toBeGreaterThanOrEqual(44);
  }
});

test('compact credits prioritize the artist at 150% interface size', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 480 });
  await page.addInitScript(() => {
    localStorage.setItem('musicos-fixture-preferences', JSON.stringify({ interface_percent: 150 }));
  });
  await page.goto('/?fixture=1');
  await expect(page.locator('.adaptive-shell')).toHaveAttribute('data-size', '150');
  const bar = page.getByRole('region', { name: 'Now playing', exact: true });
  const artist = bar.getByRole('button', { name: 'Velvet Static', exact: true });
  const album = bar.locator('.now-playing-album');
  const separator = bar.locator('.now-playing-credits > i');
  await expect(artist).toBeVisible();
  const artistWidth = (await artist.boundingBox())!.width;
  expect(artistWidth).toBeGreaterThan(45);
  await expect(album).toBeHidden();
  await expect(separator).toBeHidden();
  await expect(bar.getByRole('button', { name: 'Open player', exact: true })).toHaveAccessibleDescription('Album: Bubblewrap Lagoon');
  await settleAnimations(page);
  const controls = await bar.locator('.transport > button:visible, .mini-controls button').evaluateAll(
    buttons => buttons.map(button => button.getBoundingClientRect().y),
  );
  expect(controls).toHaveLength(6);
  expect(new Set(controls).size).toBe(1);

  await page.setViewportSize({ width: 560, height: 480 });
  await expect(page.locator('.adaptive-shell')).toHaveAttribute('data-layout', 'compact');
  await expect(album).toBeVisible();
  await expect(separator).toBeVisible();
  expect((await album.boundingBox())!.width).toBeGreaterThanOrEqual(32);
  expect((await artist.boundingBox())!.width).toBeGreaterThan((await album.boundingBox())!.width);
});

test('keyboard focus reveals the truncated title without losing the accessible description', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 480 });
  await page.goto('/?fixture=1');
  const bar = page.getByRole('region', { name: 'Now playing', exact: true });
  const lyrics = bar.getByRole('button', { name: 'Open lyrics', exact: true });
  const label = lyrics.locator('.overflow-label');
  const content = label.locator('span');
  await expect(label).toHaveAttribute('data-overflow', 'true');
  await expect(content).toHaveCSS('text-overflow', 'ellipsis');
  const position = await content.evaluate(el => getComputedStyle(el).transform);
  await bar.getByRole('button', { name: 'Open player', exact: true }).focus();
  await page.keyboard.press('Tab');
  await expect(lyrics).toBeFocused();
  await expect(lyrics).toHaveAccessibleDescription(title);
  await expect(label).toHaveCSS('mask-image', 'none');
  await expect(content).not.toHaveCSS('transform', position);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(content).toHaveCSS('transform', 'none');
});

test('keyboard focus on playback position draws a ring on the visible rail', async ({ page }) => {
  await page.goto('/?fixture=1');
  const bar = page.getByRole('region', { name: 'Now playing', exact: true });
  const seek = bar.getByRole('slider', { name: 'Playback position', exact: true });
  const rail = bar.locator('.progress-rail');
  await expect(rail).toHaveCSS('outline-style', 'none');
  await bar.getByRole('button', { name: 'Bubblewrap Lagoon', exact: true }).focus();
  await page.keyboard.press('Tab');
  await expect(seek).toBeFocused();
  await expect(rail).toHaveCSS('outline-style', 'solid');
  await expect(rail).toHaveCSS('outline-width', '2px');
  await page.keyboard.press('Tab');
  await expect(rail).toHaveCSS('outline-style', 'none');
});
