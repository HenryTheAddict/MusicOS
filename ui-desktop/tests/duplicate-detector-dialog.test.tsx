import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import DuplicateDetectorDialog from "../src/DuplicateDetectorDialog";
import type { Track } from "../src/types";

const bridge = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock("../src/bridge", () => ({ ...bridge, errorText: (error: Error) => error.message }));

const original: Track = {
  id: 1, title: "Song", artist: "Artist", album: "Album", duration: 120, track_number: 1,
  disc_number: 1, genre: "", year: 0, path: "/Music/Original.flac", stable_id: "original",
  available: true, favorited: false, cover_art_path: null,
  audio_quality: { format: "FLAC", lossless: true, sample_rate: 44100, bit_depth: 16, bitrate: 900, channels: 2 },
};
const copy: Track = {
  ...original, id: 2, path: "/Music/Copy.mp3", stable_id: "copy",
  audio_quality: { format: "MP3", lossless: false, sample_rate: 44100, bit_depth: null, bitrate: 128, channels: 2 },
};

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () { this.open = true; };
  HTMLDialogElement.prototype.close = function () { this.open = false; };
  bridge.call.mockReset();
});
afterEach(cleanup);

test("opens review, preselects the lower-quality copy, and removes only that copy", async () => {
  bridge.call.mockResolvedValue(1);
  const onRemoved = vi.fn();
  render(<DuplicateDetectorDialog enabled tracks={[copy, original]} onRemoved={onRemoved} />);
  expect((screen.getByRole("dialog") as HTMLDialogElement).open).toBe(true);
  expect(screen.getByText(/Recommended to keep/)).toBeTruthy();
  expect((screen.getByRole("checkbox", { name: "Remove /Music/Original.flac" }) as HTMLInputElement).checked).toBe(false);
  expect((screen.getByRole("checkbox", { name: "Remove /Music/Copy.mp3" }) as HTMLInputElement).checked).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Remove 1 duplicate" }));
  await waitFor(() => expect(onRemoved).toHaveBeenCalledOnce());
  expect(bridge.call).toHaveBeenCalledWith("remove_duplicate_tracks", { trackIds: [2] });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("leaves the dialog closed without matches or after dismissing the same IDs", () => {
  const noop = () => {};
  const view = render(<DuplicateDetectorDialog enabled tracks={[original]} onRemoved={noop} />);
  expect(screen.queryByRole("dialog")).toBeNull();
  view.rerender(<DuplicateDetectorDialog enabled tracks={[original, copy]} onRemoved={noop} />);
  fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
  view.rerender(<DuplicateDetectorDialog enabled tracks={[copy, original]} onRemoved={noop} />);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(bridge.call).not.toHaveBeenCalled();
});

test("allows switching the kept copy and leaves the selection available after failure", async () => {
  bridge.call.mockRejectedValue(new Error("Wait for the current library task to finish."));
  const onRemoved = vi.fn();
  render(<DuplicateDetectorDialog enabled tracks={[copy, original]} onRemoved={onRemoved} />);
  const recommended = screen.getByRole("checkbox", { name: "Remove /Music/Original.flac" }) as HTMLInputElement;
  const other = screen.getByRole("checkbox", { name: "Remove /Music/Copy.mp3" }) as HTMLInputElement;
  expect(recommended.disabled).toBe(true);
  fireEvent.click(other);
  fireEvent.click(recommended);
  fireEvent.click(screen.getByRole("button", { name: "Remove 1 duplicate" }));
  expect((await screen.findByRole("alert")).textContent).toContain("Wait for the current library task");
  expect(bridge.call).toHaveBeenCalledWith("remove_duplicate_tracks", { trackIds: [1] });
  expect(recommended.checked).toBe(true);
  expect(onRemoved).not.toHaveBeenCalled();
});
