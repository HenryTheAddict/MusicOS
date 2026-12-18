import type { Track } from "./types";

export interface DuplicateGroup {
  tracks: Track[];
  recommendedKeepId: number;
  selectedRemoveIds: number[];
}

const normalize = (value: string) => value.trim().toLowerCase().replace(/\s+/g, " ");
const durationWindow = 3;

function compareQuality(a: Track, b: Track): number {
  return Number(b.available) - Number(a.available)
    || Number(b.audio_quality?.lossless === true) - Number(a.audio_quality?.lossless === true)
    || (b.audio_quality?.bit_depth ?? 0) - (a.audio_quality?.bit_depth ?? 0)
    || (b.audio_quality?.sample_rate ?? 0) - (a.audio_quality?.sample_rate ?? 0)
    || (b.audio_quality?.bitrate ?? 0) - (a.audio_quality?.bitrate ?? 0)
    || Number(b.favorited) - Number(a.favorited)
    || a.id - b.id;
}

export function findDuplicateGroups(tracks: readonly Track[]): DuplicateGroup[] {
  const candidates = new Map<string, Track[]>();
  const seen = new Set<number>();
  for (const track of tracks) {
    if (seen.has(track.id) || !Number.isFinite(track.duration) || track.duration <= 0) continue;
    const title = normalize(track.title);
    const artist = normalize(track.artist);
    if (!title || !artist) continue;
    seen.add(track.id);
    const key = JSON.stringify([title, artist, normalize(track.album)]);
    const bucket = candidates.get(key);
    if (bucket) bucket.push(track);
    else candidates.set(key, [track]);
  }

  const groups: DuplicateGroup[] = [];
  for (const bucket of candidates.values()) {
    if (bucket.length < 2) continue;
    bucket.sort((a, b) => a.duration - b.duration || a.id - b.id);
    for (let start = 0; start < bucket.length;) {
      let end = start + 1;
      while (end < bucket.length && bucket[end].duration - bucket[start].duration <= durationWindow) end++;
      if (end - start > 1) {
        const copies = bucket.slice(start, end).sort(compareQuality);
        groups.push({
          tracks: copies,
          recommendedKeepId: copies[0].id,
          selectedRemoveIds: copies.slice(1).map(track => track.id),
        });
      }
      start = end;
    }
  }
  return groups;
}
