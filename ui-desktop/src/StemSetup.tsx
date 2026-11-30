import {useEffect,useState} from 'react';
import {call,errorText,native} from './bridge';
import {Icon} from './components';
import {useViewActive} from './ViewScope';
import type {StemModelStatus} from './types';

const available=native||(import.meta.env.DEV&&new URLSearchParams(location.search).has('fixture'));
type Action='install'|'cancel'|'remove';

export default function StemSetup(){
 const active=useViewActive();
 const [state,setState]=useState<StemModelStatus|null>(null),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 useEffect(()=>{
  if(!active||!available||busy)return;
  let alive=true,timer:ReturnType<typeof setTimeout>|undefined;
  const refresh=async()=>{
   try{
    const next=await call('stem_setup',{action:'status'});
    if(!alive)return;
    setState(next);
    if(next.running)timer=setTimeout(()=>void refresh(),1500);
   }catch(e){if(alive)setError(errorText(e));}
  };
  void refresh();
  return()=>{alive=false;clearTimeout(timer);};
 },[active,busy]);
 const run=async(action:Action)=>{
  setBusy(true);setError('');
  try{setState(await call('stem_setup',{action}));}
  catch(e){setError(errorText(e));}
  finally{setBusy(false);}
 };
 const status=!available||state?.supported===false?'Unavailable':state?.running?'Downloading':state?.ready?'Installed':error?'Needs attention':!state?'Checking…':'Not installed';
 return <article className="settings-tile model-card" aria-labelledby="stem-model-heading">
  <header className="model-card-header"><Icon name="Song"/><div><h2 id="stem-model-heading">HTDemucs stem separation</h2><p>Separates vocals, drums, bass, and other instruments locally. Choose Vocals or Instrumental in Audio controls; quick separation plays until the AI version is ready.</p></div></header>
  <div className="model-row"><div><strong>Four-stem audio model</strong><small>180.5 MB · CPU · ONNX Runtime</small></div><span className="setup-status" role="status">{status}</span></div>
  {state?.running&&<progress aria-label="Stem model download" max={state.total} value={state.downloaded}/>}
  {state?.supported&&<div className="model-actions">{state.running
   ?<button className="soft-action" disabled={busy} onClick={()=>void run('cancel')}>Cancel download</button>
   :state.ready
    ?<button className="soft-action" disabled={busy} onClick={()=>void run('remove')}>Remove stem model</button>
    :<button className="sketch-button" disabled={busy} onClick={()=>void run('install')}>{state.error?'Retry download':'Download stem model'}</button>}</div>}
  {(error||state?.error)&&<p className="inline-error" role="alert">{error||state?.error}</p>}
  <details className="model-details"><summary>Model details</summary><p>Meta’s HTDemucs, with an ONNX export by Demucs Web. Music files never leave this device.</p><a href="https://huggingface.co/timcsy/demucs-web-onnx" onClick={e=>{if(native){e.preventDefault();void call('open_provider',{url:e.currentTarget.href});}}}>Model source ↗</a></details>
 </article>;
}
