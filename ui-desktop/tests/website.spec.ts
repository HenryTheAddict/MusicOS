import { expect, test } from "@playwright/test";
import { serveWebsite } from "./support/website-server.mjs";

let server: Awaited<ReturnType<typeof serveWebsite>>;

test.beforeAll(async () => {
  server = await serveWebsite();
});

test.afterAll(async () => {
  await server?.close();
});

test("album palette, playback, lyrics, and visualizer follow the demo track", async ({ page }) => {
  await page.goto(server.url);
  await page.getByRole("button", { name: "Mute preview" }).click();
  const background = await page.locator("html").evaluate(element => getComputedStyle(element).backgroundColor);
  await page.getByRole("button", { name: "Discovery by Daft Punk" }).click();
  await expect(page.locator("#active-title")).toHaveText("One More Time");
  await expect.poll(() => page.locator("html").evaluate(element => getComputedStyle(element).backgroundColor)).not.toBe(background);
  await expect.poll(async () => Number(await page.locator("#seek").inputValue())).toBeGreaterThan(0);
  await page.getByRole("button", { name: "Pause preview" }).click();
  await page.getByRole("button", { name: "Watch it fill the spaces" }).click();
  await expect(page.getByLabel("Seek preview")).toHaveValue("12");
  await expect(page.locator(".lyric-line[aria-current=true] .sung")).toHaveCount(1);
  await page.getByRole("tab", { name: "Visualizer" }).click();
  await expect(page.locator("#visualizer-title")).toHaveText("One More Time · Daft Punk");
});

test("SuperCommand handles matches and empty queries and persists theme", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto(server.url);
  await page.keyboard.press("Control+k");
  const input = page.getByRole("searchbox");
  await input.fill("xyz-no-track");
  await expect(page.getByText("No results.")).toBeVisible();
  await input.fill("/theme dark");
  await input.press("Enter");
  await expect(page.getByRole("dialog", { name: "SuperCommand" })).not.toBeVisible();
  await page.reload();
  await expect(page.getByRole("button", { name: "Switch to Light mode" })).toBeVisible();
});

test("Sparklist reacts to hearts and DJ AutoMix reaches Deck B", async ({ page }) => {
  await page.goto(server.url);
  await page.getByRole("tab", { name: "Sparklist" }).click();
  await page.getByRole("button", { name: "Hearted", exact: true }).click();
  await expect(page.getByText("No tracks match these rules.")).toBeVisible();
  await page.getByRole("button", { name: "Heart track" }).click();
  await expect(page.locator("#spark-count")).toHaveText("1 track");
  await page.getByRole("tab", { name: "DJ Mode" }).click();
  await page.getByRole("button", { name: "Mute preview" }).click();
  await page.getByRole("button", { name: "Trigger AutoMix" }).click();
  await expect(page.locator("#mix-status")).toHaveText("Mixing · aligned at 125 BPM");
  await expect(page.getByLabel("Deck crossfader")).toHaveValue("100");
  await expect(page.locator("#mix-status")).toHaveText("Deck B · aligned at 125 BPM");
});

test("screenshot filtering and viewer work on a phone with Reduced Motion", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(server.url);
  await expect(page.getByRole("button", { name: "Reduced Motion" })).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Compact", exact: true }).click();
  await expect(page.locator(".gallery-item")).toHaveCount(2);
  await page.getByRole("button", { name: "Open Compact library screenshot" }).click();
  await expect(page.getByRole("dialog", { name: "Screenshot viewer" })).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(page.locator("#lightbox-title")).toHaveText("Tall window");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "Screenshot viewer" })).not.toBeVisible();
  expect(await page.locator("body").evaluate(element => element.scrollWidth)).toBe(390);
});

test("the visual preview still runs when Web Audio is unavailable", async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(window, "AudioContext", { value: undefined }));
  await page.goto(server.url);
  await page.getByRole("button", { name: "Play preview" }).click();
  await expect(page.locator("#audio-status")).toContainText("Audio is unavailable");
  await expect.poll(async () => Number(await page.getByLabel("Seek preview").inputValue())).toBeGreaterThan(0);
});
