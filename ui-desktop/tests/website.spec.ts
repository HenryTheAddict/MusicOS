import { expect, test } from "@playwright/test";
import { serveWebsite } from "./support/website-server.mjs";

let server: Awaited<ReturnType<typeof serveWebsite>>;

test.beforeAll(async () => {
  server = await serveWebsite();
});

test.afterAll(async () => {
  await server?.close();
});

for (const [device, width, height] of [["desktop", 1440, 900], ["mobile", 390, 844]] as const) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`${device} ${colorScheme} shows downloads and eight screenshots without errors or overflow`, async ({ page }) => {
      const errors: string[] = [];
      page.on("pageerror", error => errors.push(error.message));
      page.on("console", message => { if (message.type() === "error") errors.push(message.text()); });
      page.on("response", response => { if (response.status() >= 400) errors.push(response.url()); });
      page.on("requestfailed", request => errors.push(request.url()));
      await page.setViewportSize({ width, height });
      await page.emulateMedia({ colorScheme });
      await page.goto(server.url);

      await expect(page.getByRole("heading", { level: 1 })).toHaveText("musicOS");
      await expect(page.getByRole("heading", { name: "Screenshots" })).toBeVisible();
      await expect(page.getByRole("button", { name: `Switch to ${colorScheme === "dark" ? "Light" : "Dark"} mode` })).toBeVisible();
      const repo = "https://github.com/HenryTheAddict/MusicOS";
      for (const name of ["macOS", "Windows", "Linux"]) {
        await expect(page.getByRole("link", { name: new RegExp(`^${name}`) })).toHaveAttribute("href", `${repo}/releases`);
      }
      await expect(page.getByRole("link", { name: /^Android/ })).toHaveAttribute("href", `${repo}/blob/main/docs/android-offline-sync.md`);
      await expect(page.getByRole("link", { name: /^Handheld/ })).toHaveAttribute("href", `${repo}/blob/main/docs/embedded-qemu-baseline.md`);
      const screenshots = page.locator(".gallery-item:visible");
      await expect(screenshots).toHaveCount(8);
      await screenshots.locator("img").evaluateAll(images => Promise.all(images.map(image => {
        const thumbnail = image as HTMLImageElement;
        thumbnail.loading = "eager";
        return thumbnail.decode();
      })));
      expect(await page.locator("html").evaluate(node => node.scrollWidth)).toBe(width);
      expect(errors).toEqual([]);
    });
  }
}

test("screenshot filters and lightbox support keyboard navigation", async ({ page }) => {
  await page.goto(server.url);
  const visible = page.locator(".gallery-item:visible");
  for (const [category, count] of [["Desktop", 5], ["Compact", 2], ["Handheld", 1], ["All", 8]] as const) {
    await page.getByRole("button", { name: category, exact: true }).click();
    await expect(visible).toHaveCount(count);
  }
  await page.getByRole("button", { name: "Compact", exact: true }).click();
  const galleryLink = page.getByRole("link", { name: "Open Compact screenshot" });
  await galleryLink.click();
  await expect(page.getByRole("dialog", { name: "Compact" })).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("dialog", { name: "Tall" })).toBeVisible();
  await expect(page.locator("#lightbox-image")).toHaveAttribute("src", /compact-tall\.png$/);
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("dialog", { name: "Compact" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).not.toBeVisible();
  await expect(galleryLink).toBeFocused();

  await page.getByRole("button", { name: "Handheld", exact: true }).click();
  await page.getByRole("link", { name: "Open Handheld screenshot" }).click();
  await expect(page.getByRole("button", { name: "Next screenshot" })).toBeDisabled();
});

test("Light and Dark mode and Reduced Motion overrides persist", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light", reducedMotion: "no-preference" });
  await page.goto(server.url);
  await page.getByRole("button", { name: "Switch to Dark mode" }).click();
  await expect(page.locator("html")).toHaveCSS("color-scheme", "dark");
  const motion = page.getByRole("button", { name: "Reduced Motion" });
  await motion.click();
  await expect(motion).toHaveAttribute("aria-pressed", "true");
  await page.reload();
  await expect(page.locator("html")).toHaveCSS("color-scheme", "dark");
  await expect(motion).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Switch to Light mode" }).click();
  await expect(page.locator("html")).toHaveCSS("color-scheme", "light");
  await motion.click();
  await expect(motion).toHaveAttribute("aria-pressed", "false");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await expect(motion).toBeDisabled();
  await expect(motion).toHaveAttribute("aria-pressed", "true");
});
