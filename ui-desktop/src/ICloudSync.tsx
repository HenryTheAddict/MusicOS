import {open} from '@tauri-apps/plugin-dialog';
import {useEffect, useRef, useState} from 'react';
import {call, errorText, native, subscribe} from './bridge';
import {Icon} from './components';
import ThemedSwitch from './ThemedSwitch';
import type {ICloudRequest, ICloudStatus} from './types';
import {useViewActive} from './ViewScope';

const working = (status: ICloudStatus | null) => !!status && ['saving', 'checking', 'merging'].includes(status.phase);
const when = (seconds: number) => new Date(seconds * 1000).toLocaleString(undefined, {dateStyle: 'medium', timeStyle: 'short'});

export default function ICloudSync() {
  const active = useViewActive();
  const [status, setStatus] = useState<ICloudStatus | null>(null);
  const [error, setError] = useState('');
  const [review, setReview] = useState<string | null>(null);
  const mounted = useRef(true);
  async function send(request: ICloudRequest) {
    setError('');
    try { const next = await call('icloud_sync', {request}); if (mounted.current) setStatus(next); }
    catch (e) { if (mounted.current) setError(errorText(e)); }
  }
  useEffect(() => {
    mounted.current = true;
    if (!active) return;
    void send({action: 'status'});
    let stop = () => {};
    void subscribe<ICloudStatus>('icloud', next => { if (mounted.current) setStatus(next); }).then(unlisten => { stop = unlisten; });
    return () => { mounted.current = false; stop(); };
  }, [active]);
  const busy = working(status);
  useEffect(() => {
    if (!busy || !active) return;
    const timer = setInterval(() => void send({action: 'status'}), 1000);
    return () => clearInterval(timer);
  }, [busy, active]);
  async function choose() {
    const folder = await open({directory: true, title: 'Choose an iCloud Drive folder'}).catch(e => { setError(errorText(e)); return null; });
    if (typeof folder === 'string') void send({action: 'connect', folder});
  }
  const copy = status?.copies.find(c => c.device === review);
  const others = status?.copies.filter(c => !c.current) ?? [];
  const phase = !status ? 'Checking iCloud Drive…'
    : status.phase === 'saving' ? `Transferring to iCloud Drive…${status.total ? ` ${status.completed} of ${status.total} songs` : ''}`
    : status.phase === 'checking' ? 'Looking for library copies…'
    : status.phase === 'merging' ? `Merging…${status.total ? ` ${status.completed} of ${status.total} songs` : ''}`
    : !status.connected ? 'Not connected'
    : status.last_saved ? `${status.folder} · Saved ${when(status.last_saved)}` : `${status.folder} · Not saved yet`;
  return <article className="integration-card icloud-sync">
    <div className="integration-heading"><Icon name="Cloud"/><div><h3>iCloud Drive</h3><p>Share your library with musicOS on iPhone and your other computers.</p></div>
      <ThemedSwitch label="Save to iCloud automatically" checked={status?.automatic ?? false} disabled={!status?.connected || busy} onChange={enabled => void send({action: 'automatic', enabled})}/>
    </div>
    <p className="integration-status" role="status">{phase}</p>
    {status?.message && !error && <p className="integration-status icloud-message">{status.message}</p>}
    {!status?.connected ? <div className="icloud-actions">
      {status?.detected && <button disabled={!native} onClick={() => void send({action: 'connect'})}>Use iCloud Drive</button>}
      <button className={status?.detected ? 'text-link' : undefined} disabled={!native} onClick={() => void choose()}>{status?.detected ? 'Choose another folder…' : 'Choose iCloud Drive folder…'}</button>
    </div> : <>
      <div className="icloud-actions">
        {busy ? <button onClick={() => void send({action: 'cancel'})}>Stop</button> : <>
          <button onClick={() => void send({action: 'save'})}>Transfer library to iCloud</button>
          <button onClick={() => void send({action: 'find'})}>Find library copies</button>
        </>}
      </div>
      <p className="integration-privacy icloud-lossless">Lossless: original files are copied bit-for-bit and checked, never re-encoded.</p>
      {others.length > 0 && <ul className="icloud-copies" aria-label="Library copies">
        {others.map(c => <li key={c.device}><div><strong>{c.name}</strong><span>{c.songs} songs · {when(c.updated)}</span></div>
          <button disabled={busy} onClick={() => setReview(c.device)}>Review</button></li>)}
      </ul>}
      {copy && <div className="authorization-step icloud-review" role="group" aria-label="Review library copy">
        <p>Merge {copy.songs} songs, favorites and playlists from {copy.name}? Songs already here stay as they are and new songs are copied into your music folder.</p>
        <button disabled={busy} onClick={() => { setReview(null); void send({action: 'merge', device: copy.device, updated: copy.updated}); }}>Merge into this library</button>
        <button className="text-link" onClick={() => setReview(null)}>Cancel</button>
      </div>}
      <details className="integration-setup"><summary><Icon name="Back"/>Manage iCloud Drive</summary><div className="integration-setup-body">
        <p className="integration-privacy">Songs (in their original quality), cover art, favorites and playlists are copied into “musicOS Library” in this folder. Accounts, keys and playback history stay on this computer. On iPhone, choose the same folder in musicOS iCloud settings.</p>
        <button className="text-link" disabled={busy || !native} onClick={() => void choose()}>Choose another folder…</button>
        <button disabled={busy} onClick={() => { setReview(null); void send({action: 'disconnect'}); }}>Disconnect folder</button>
      </div></details>
    </>}
    {error && <div className="inline-error" role="alert"><p>iCloud Drive didn’t finish.</p><details><summary>Details</summary>{error}</details></div>}
  </article>;
}
