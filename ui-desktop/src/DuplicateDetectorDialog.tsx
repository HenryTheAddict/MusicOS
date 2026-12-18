import { useEffect, useMemo, useRef, useState } from "react";
import { call, errorText } from "./bridge";
import { findDuplicateGroups, type DuplicateGroup } from "./duplicates";
import type { Track } from "./types";

function signature(groups: DuplicateGroup[]) {
  return groups.flatMap(group => group.tracks.map(track => track.id)).sort((a, b) => a - b).join(",");
}

function qualityLabel(track: Track) {
  const quality = track.audio_quality;
  return [
    quality?.format || /\.([^./\\]+)$/.exec(track.path)?.[1].toUpperCase() || "Unknown format",
    quality?.lossless && "Lossless",
    quality?.bit_depth && `${quality.bit_depth}-bit`,
    quality?.sample_rate && `${quality.sample_rate / 1000} kHz`,
    quality?.bitrate && `${quality.bitrate} kbps`,
    !track.available && "Unavailable",
  ].filter(Boolean).join(" · ");
}

export default function DuplicateDetectorDialog({ tracks, enabled, onRemoved }: {
  tracks: readonly Track[];
  enabled: boolean;
  onRemoved: () => void;
}) {
  const groups = useMemo(() => findDuplicateGroups(tracks), [tracks]);
  const key = signature(groups);
  const [dismissed, setDismissed] = useState(() => new Set<string>());
  if (!enabled || !key || dismissed.has(key)) return null;

  function dismiss(remaining?: string) {
    setDismissed(old => new Set(remaining ? [...old, key, remaining] : [...old, key]));
  }

  return <DuplicateReview key={key} groups={groups} onDismiss={() => dismiss()} onRemove={async ids => {
    await call("remove_duplicate_tracks", { trackIds: ids });
    const removed = new Set(ids);
    dismiss(signature(findDuplicateGroups(tracks.filter(track => !removed.has(track.id)))));
    onRemoved();
  }} />;
}

function DuplicateReview({ groups, onDismiss, onRemove }: {
  groups: DuplicateGroup[];
  onDismiss: () => void;
  onRemove: (ids: number[]) => Promise<void>;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [selection, setSelection] = useState<Set<number> | null>(null);
  const selected = selection ?? new Set(groups.flatMap(group => group.selectedRemoveIds));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    const node = dialog.current;
    node?.showModal();
    return () => { if (node?.open) node.close(); };
  }, []);

  async function remove() {
    setBusy(true);
    setError("");
    try {
      await onRemove([...selected]);
    } catch (cause) {
      setError(errorText(cause));
      setBusy(false);
    }
  }

  return <dialog className="import-dialog duplicate-dialog" ref={dialog} aria-labelledby="duplicate-review-title"
    onCancel={event => { event.preventDefault(); if (!busy) onDismiss(); }}>
    <h2 id="duplicate-review-title">Review possible duplicates</h2>
    <p>Choose which copies to remove from MusicOS. Your audio files will stay where they are.</p>
    <div className="duplicate-groups">
      {groups.map(group => {
        const song = group.tracks[0];
        const kept = group.tracks.filter(track => !selected.has(track.id)).length;
        return <fieldset key={Math.min(...group.tracks.map(track => track.id))}>
          <legend>{song.title} · {song.artist}{song.album && ` · ${song.album}`}</legend>
          {group.tracks.map(track => <label key={track.id}>
            <input type="checkbox" checked={selected.has(track.id)}
              aria-label={`Remove ${track.path}`}
              disabled={busy || (kept === 1 && !selected.has(track.id))}
              onChange={event => {
                const next = new Set(selected);
                if (event.target.checked) next.add(track.id);
                else next.delete(track.id);
                setSelection(next);
              }} />
            <span>
              <strong>{qualityLabel(track)}</strong>
              {track.id === group.recommendedKeepId && <span> · Recommended to keep</span>}
              <small>{track.path}</small>
            </span>
          </label>)}
        </fieldset>;
      })}
    </div>
    {error && <p role="alert">{error}</p>}
    <div className="tool-actions">
      <button autoFocus disabled={busy} onClick={onDismiss}>Dismiss</button>
      <button className="primary" disabled={busy || !selected.size} onClick={() => void remove()}>
        {busy ? "Removing…" : `Remove ${selected.size} duplicate${selected.size === 1 ? "" : "s"}`}
      </button>
    </div>
  </dialog>;
}
