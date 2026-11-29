import { expect, test, vi } from "vitest";
import { ArtworkRequestCache } from "../src/artworkRequestCache";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

test("caps completed artwork lookups and retains recently used entries", async () => {
  const cache = new ArtworkRequestCache<string | null>(2);
  const hit = vi.fn(async () => "cover");
  const miss = vi.fn(async () => null);
  const first = cache.get("a", hit);
  await first;
  await cache.get("b", miss);
  expect(cache.get("a", hit)).toBe(first);
  await cache.get("c", hit);
  expect(cache.get("a", hit)).toBe(first);
  await cache.get("b", miss);
  expect(hit).toHaveBeenCalledTimes(2);
  expect(miss).toHaveBeenCalledTimes(2);
});

test("coalesces pending requests even while completed entries are evicted", async () => {
  const cache = new ArtworkRequestCache<string>(1);
  const pending = deferred<string>();
  const load = vi.fn(() => pending.promise);
  cache.get("pending", load);
  await cache.get("a", async () => "a");
  await cache.get("b", async () => "b");
  expect(cache.get("pending", load)).toBe(pending.promise);
  expect(load).toHaveBeenCalledTimes(1);
  pending.resolve("cover");
  await pending.promise;
});

test("invalidation and failures cannot remove or restore newer requests", async () => {
  const cache = new ArtworkRequestCache<string>(1);
  const previous = deferred<string>();
  const next = deferred<string>();
  cache.get("cover", () => previous.promise);
  cache.clear();
  cache.get("cover", () => next.promise);
  previous.resolve("stale");
  await previous.promise;
  expect(cache.get("cover", vi.fn())).toBe(next.promise);
  next.reject(new Error("missing"));
  await expect(next.promise).rejects.toThrow("missing");
  expect(await cache.get("cover", async () => "recovered")).toBe("recovered");
});
