import { expect, test } from "vitest";
import { findDuplicateGroups } from "../src/duplicates";
import type { AudioQualityInfo, Track } from "../src/types";

const quality: AudioQualityInfo = {
  format: "FLAC", lossless: true, bit_depth: 16, sample_rate: 44100, bitrate: 900, channels: 2,
};

function track(id: number, overrides: Partial<Track> = {}): Track {
  return {
    id, path: `/Music/${id}.flac`, stable_id: String(id), title: "Song", artist: "The Artist",
    album: "The Album", duration: 120, track_number: 1, disc_number: 1, genre: "", year: 0,
    available: true, favorited: false, cover_art_path: null, ...overrides,
  };
}

test("groups normalized metadata but not different releases, artists, or versions", () => {
  const groups = findDuplicateGroups([
    track(1), track(2, { title: " SONG ", artist: "the   artist", album: " THE album " }),
    track(3, { album: "Live" }), track(4, { artist: "Another artist" }),
    track(5, { title: "Song (Remix)" }), track(6, { duration: 190 }),
  ]);
  expect(groups.map(group => group.selectedRemoveIds)).toEqual([[2]]);
});

test("does not chain durations across a gap larger than three seconds", () => {
  const groups = findDuplicateGroups([
    track(1, { duration: 120 }), track(2, { duration: 123 }),
    track(3, { duration: 126 }), track(4, { duration: 128 }),
  ]);
  expect(groups.map(group => group.tracks.map(copy => copy.id))).toEqual([[1, 2], [3, 4]]);
});

test("ranks availability, losslessness, depth, sample rate, bitrate, favorites, then id", () => {
  const specs = (value: Partial<AudioQualityInfo> = {}) => ({ audio_quality: { ...quality, ...value } });
  const groups = findDuplicateGroups([
    track(1, { ...specs({ bit_depth: 32 }), available: false }),
    track(2, specs({ lossless: false, bit_depth: 32 })),
    track(3, specs()),
    track(4, specs({ bit_depth: 24 })),
    track(5, specs({ bit_depth: 24, sample_rate: 48000 })),
    track(6, specs({ bit_depth: 24, sample_rate: 48000, bitrate: 1200 })),
    track(7, { ...specs({ bit_depth: 24, sample_rate: 48000, bitrate: 1200 }), favorited: true }),
    track(8, { ...specs({ bit_depth: 24, sample_rate: 48000, bitrate: 1200 }), favorited: true }),
  ]);
  expect(groups[0].recommendedKeepId).toBe(7);
  expect(groups[0].selectedRemoveIds).toEqual([8, 6, 5, 4, 3, 2, 1]);
});

test("ignores duplicate ids, missing identification, and unknown lengths", () => {
  expect(findDuplicateGroups([])).toEqual([]);
  expect(findDuplicateGroups([
    track(1), track(1), track(2, { duration: 0 }), track(3, { duration: Infinity }),
    track(4, { title: " " }), track(5, { artist: "" }),
  ])).toEqual([]);
});
