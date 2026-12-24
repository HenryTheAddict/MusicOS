import {open} from '@tauri-apps/plugin-dialog';
import {useEffect, useRef, useState} from 'react';
import {call, errorText, native, subscribe} from './bridge';
import {Icon} from './components';
import ThemedSwitch from './ThemedSwitch';
import type {ICloudRequest, ICloudStatus} from './types';
import {useViewActive} from './ViewScope';

const working = (status: ICloudStatus | null) => status?.phase === 'syncing';
const when = (seconds: number) => new Date(seconds * 1000).toLocaleString(undefined, {dateStyle: 'medium', timeStyle: 'short'});

export default function ICloudSync() {
  const active = useViewActive();
  const [status, setStatus] = useState<ICloudStatus | null>(null);
  const [error, setError] = useState('');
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
  const others = status?.copies.filter(c => !c.current) ?? [];
  const phase = !status ? 'Checking iCloud Drive…'
    : status.phase === 'syncing' ? `Syncing with iCloud Drive…${status.total ? ` ${status.completed} of ${status.total} songs` : ''}`
    : !status.connected ? 'Not connected'
    : status.last_saved ? `${status.folder} · Synced ${when(status.last_saved)}${status.waiting ? ` · ${status.waiting} ${status.waiting === 1 ? 'file' : 'files'} still on the way` : ''}` : `${status.folder} · Not synced yet`;
  return <article className="integration-card icloud-sync">
    <div className="integration-heading"><Icon name="Cloud"/><div><h3>iCloud Drive</h3><p>One library across musicOS on iPhone and your other computers.</p></div>
      <ThemedSwitch label="Keep in sync" checked={status?.automatic ?? false} disabled={!status?.connected || busy} onChange={enabled => void send({action: 'automatic', enabled})}/>
    </div>
    <p className="integration-status" role="status">{phase}</p>
    {status?.message && !error && <p className="integration-status icloud-message">{status.message}</p>}
    {!status?.connected ? <div className="icloud-actions">
      {status?.detected && <button disabled={!native} onClick={() => void send({action: 'connect'})}>Use iCloud Drive</button>}
      <button className={status?.detected ? 'text-link' : undefined} disabled={!native} onClick={() => void choose()}>{status?.detected ? 'Choose another folder…' : 'Choose iCloud Drive folder…'}</button>
    </div> : <>
      <div className="icloud-actions">
        {busy ? <button onClick={() => void send({action: 'cancel'})}>Stop</button>
          : <button onClick={() => void send({action: 'sync'})}>Sync now</button>}
      </div>
      <p className="integration-privacy icloud-lossless">Lossless: songs keep their original files, checked and never re-encoded. Songs already in iCloud Drive are not copied again.</p>
      {others.length > 0 && <ul className="icloud-copies" aria-label="Devices in this library">
        {others.map(c => <li key={c.device}><div><strong>{c.name}</strong><span>{c.songs} songs · Updated {when(c.updated)}</span></div></li>)}
      </ul>}
      <details className="integration-setup"><summary><Icon name="Back"/>Manage iCloud Drive</summary><div className="integration-setup-body">
        <p className="integration-privacy">Songs (in their original quality), cover art, favorites, lyrics, song details, playlists and smart playlists live in “musicOS Library” in this folder. Your computers stay matched: renaming, reordering, removing or deleting a playlist on one does the same on the others. Deleting a song only affects this computer. Sparklists, accounts, keys and playback history stay here. On iPhone, choose the same folder in musicOS iCloud settings.</p>
        <button className="text-link" disabled={busy || !native} onClick={() => void choose()}>Choose another folder…</button>
        <button disabled={busy} onClick={() => void send({action: 'disconnect'})}>Disconnect folder</button>
      </div></details>
    </>}
    {error && <div className="inline-error" role="alert"><p>iCloud Drive didn’t finish.</p><details><summary>Details</summary>{error}</details></div>}
  </article>;
}
