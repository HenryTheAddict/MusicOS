import {useEffect,useRef,useState} from 'react';
import {AssetIcon as Icon} from '../../ui-desktop/src/AssetIcon';
import {request,errorText} from './bridge';

type LibraryCopy={device:string;name:string;songs:number;updated:number;current:boolean};
type CloudStatus={
 phase:'idle'|'checking'|'saving'|'importing'|'downloading'|'error';
 automatic:boolean;connected:boolean;folder?:string;last_saved?:number;
 copies:LibraryCopy[];song_count:number;streaming_count?:number;cache_bytes?:number;message?:string;
 outcome?:'done'|'partial'|'cancelled'|'error';
};
// The index applied from each device, and whether its songs were left streaming.
type Applied=Record<string,{updated:number;stream:boolean}>;

const working:Record<string,string>={checking:'Checking iCloud Drive…',saving:'Saving library files…',importing:'Syncing songs from your other devices…',downloading:'Downloading songs for offline listening…'};
const APPLIED='musicos-cloud-applied',STREAM='musicos-cloud-stream';
const readApplied=():Applied=>{
 try{
  const saved=JSON.parse(localStorage.getItem(APPLIED)??'{}')??{};
  return Object.fromEntries(Object.entries(saved).map(([device,v])=>[device,typeof v==='number'?{updated:v,stream:true}:v as Applied[string]]));
 }catch{return {};}
};
// A copy needs importing when it changed, or when its songs were streamed and are now wanted offline.
const needsImport=(copy:LibraryCopy,applied:Applied,stream:boolean)=>{
 const seen=applied[copy.device];
 return !copy.current&&(!seen||seen.updated!==copy.updated||(seen.stream&&!stream));
};
const pause=(ms:number)=>new Promise(done=>setTimeout(done,ms));
const megabytes=(bytes:number)=>bytes<1e9?`${Math.round(bytes/1e6)} MB`:`${(bytes/1e9).toFixed(1)} GB`;

export default function CloudSettings(){
 const [open,setOpen]=useState(false),[state,setState]=useState<CloudStatus>(),[pending,setPending]=useState(false);
 const [error,setError]=useState(''),[stream,setStream]=useState(()=>localStorage.getItem(STREAM)!=='false');
 const busy=!!state&&!!working[state.phase],stopped=useRef(false);
 useEffect(()=>{
  if(!open)return;
  let active=true;
  const read=()=>request({action:'cloud_status'}).then((status:CloudStatus)=>{if(active)setState(status);})
   .catch(e=>{if(active)setError(errorText(e));});
  void read();
  const interval=busy?window.setInterval(()=>{if(!document.hidden)void read();},900):undefined;
  return()=>{active=false;clearInterval(interval);};
 },[open,busy]);

 async function settle(){
  for(;;){const status:CloudStatus=await request({action:'cloud_status'});setState(status);if(!working[status.phase])return status;await pause(900);}
 }
 // One shared library: every other device's changes are applied as they appear, then this iPhone publishes its own.
 async function sync(mode=stream){
  if(pending)return;
  setPending(true);setError('');stopped.current=false;
  try{
   await request({action:'cloud_list'});
   let status=await settle();
   if(stopped.current||status.outcome!=='done')return;
   const applied=readApplied();
   for(const copy of status.copies.filter(c=>needsImport(c,applied,mode))){
    await request({action:'cloud_import',device:copy.device,updated:copy.updated,stream:mode});
    status=await settle();
    // Only a confirmed import is checkpointed, so a stopped or failed one is tried again next time.
    if(stopped.current||status.outcome!=='done')return;
    applied[copy.device]={updated:copy.updated,stream:mode};localStorage.setItem(APPLIED,JSON.stringify(applied));
   }
   // Songs streamed before stay in the library even when no device lists them any more, so download them directly.
   // Songs this folder cannot provide keep streaming without holding back the upload; the warning stays visible.
   let warning='';
   if(!mode&&status.streaming_count){
    await request({action:'cloud_offline'});
    status=await settle();
    if(stopped.current||(status.outcome!=='done'&&status.outcome!=='partial'))return;
    if(status.outcome==='partial')warning=status.message??'';
   }
   if(status.song_count){
    await request({action:'cloud_upload'});
    const saved=await settle();
    if(warning&&saved.outcome==='done')setState({...saved,message:warning});
   }
  }catch(e){setError(errorText(e));void request({action:'cloud_status'}).then(setState).catch(()=>{});}
  finally{setPending(false);}
 }
 const connected=!!state?.connected,synced=useRef(false);
 useEffect(()=>{
  if(!open||!connected){synced.current=false;return;}
  if(!pending&&!synced.current){synced.current=true;void sync();}
 },[open,connected,pending]);

 async function run(action:string,args:Record<string,unknown>={}){
  if(pending)return;
  setPending(true);setError('');
  try{setState(await request({action,...args}));}
  catch(e){setError(errorText(e));void request({action:'cloud_status'}).then(setState).catch(()=>{});}
  finally{setPending(false);}
 }

 return <details className="phone-cloud" onToggle={event=>setOpen(event.currentTarget.open)}>
  <summary><Icon name="Storage"/><span><strong>iCloud Drive</strong><small>One library across your devices</small></span><Icon name="Back"/></summary>
  {open&&<div className="phone-cloud-body">
   {!state?.connected?<><p>Choose a folder in iCloud Drive for your downloaded songs, playlists, favorites, cover art, and lyrics. On your Mac and other iPhones, choose the same folder and they stay in sync automatically.</p>
    <button className="phone-cloud-primary" disabled={pending} onClick={()=>void run('cloud_choose')}>Choose iCloud Drive folder</button>
   </>:<>
    <p><strong>{state.folder}</strong> · {state.song_count} downloaded {state.song_count===1?'song':'songs'}{state.streaming_count?` · ${state.streaming_count} streaming from iCloud`:''}</p>
    {!!state.streaming_count&&<div className="phone-cloud-stream">
     <small>Streamed songs download when you play them. Recently played ones stay cached ({megabytes(state.cache_bytes??0)}) and iOS can clear them when space runs low.</small>
     <button disabled={pending||!state.cache_bytes} onClick={()=>void run('cloud_clear_cache')}>Clear streaming cache</button>
    </div>}
    {state.last_saved!==undefined&&<small>Last synced {new Date(state.last_saved*1000).toLocaleString()}</small>}
    <label className="phone-setting-row"><span><strong>Save in background</strong><small>Refresh this iPhone’s copy when iOS schedules library sync.</small></span>
     <input type="checkbox" role="switch" checked={state.automatic} disabled={pending||busy} onChange={e=>{const enabled=e.target.checked;setState({...state,automatic:enabled});void run('cloud_auto',{enabled});}}/></label>
    <label className="phone-setting-row"><span><strong>Stream from iCloud</strong><small>Songs from your other devices play from iCloud Drive instead of being stored again on this iPhone. Turn off to keep them for offline listening.</small></span>
     <input type="checkbox" role="switch" checked={stream} disabled={pending||busy} onChange={e=>{const on=e.target.checked;setStream(on);localStorage.setItem(STREAM,String(on));if(!on)void sync(false);}}/></label>
    <div className="phone-cloud-actions">
     <button className="phone-cloud-primary" disabled={pending||busy} onClick={()=>void sync()}>Sync now</button>
     {busy&&<button onClick={()=>{stopped.current=true;void request({action:'cloud_cancel'}).then(setState).catch(()=>{});}}>Stop syncing</button>}
    </div>
    {state.copies.some(c=>!c.current)&&<ul aria-label="Devices in this library">{state.copies.filter(c=>!c.current).map(copy=><li key={copy.device}>
     <span><strong>{copy.name}</strong><small>{copy.songs} songs · Updated {new Date(copy.updated*1000).toLocaleString()}</small></span>
    </li>)}</ul>}
    <button disabled={pending||busy} onClick={()=>{localStorage.removeItem(APPLIED);void run('cloud_disconnect');}}>Disconnect folder</button>
   </>}
   {(busy||state?.message)&&<p role="status">{busy?working[state!.phase]:state?.message}</p>}
   {error&&<p role="alert">{error}</p>}
  </div>}
 </details>;
}
