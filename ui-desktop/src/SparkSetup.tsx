import './sparkSetup.css';
import {installSparkModel} from './sparkModel';
import {displayData,peekDisplayData,invalidateDisplay} from './displayData';
import {useViewActive} from './ViewScope';
import ThemedSwitch from './ThemedSwitch';
import {Icon} from './components';
import {openModels} from './modelSettings';
import {useEffect,useState,useRef} from 'react';
import {open} from '@tauri-apps/plugin-dialog';
import {call,errorText,native} from './bridge';
import type {SparkRequest,SparkState} from './types';
export function sparkSetupStatus(enabled:boolean,state:SparkState|null,error:string){return !enabled?'Beta off':error||state?.installation?.error?'Needs attention':state?.installation?.running?'Installing':!state?'Checking setup':!state.ready?'Setup needed':state.analysis?.running?(state.analysis.paused?'Preparation paused':'Preparing songs'):state.analyzed<2?'Songs not prepared':'Ready';}
export default function SparkSetup({enabled,onChange,model=false,onManageModels=()=>openModels()}:{enabled:boolean;onChange:(enabled:boolean)=>void;model?:boolean;onManageModels?:()=>void}){
 const active=useViewActive();
 const [state,setState]=useState<SparkState|null>(()=>peekDisplayData('sparklist',{request:{action:'status'}})??null),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 const previouslyReady=useRef(!!state?.ready);
 const refreshRef=useRef<()=>Promise<void>>(async()=>{});
 const working=!!state?.installation?.running||!!state?.analysis?.running&&!state.analysis.paused;
 useEffect(()=>{if(!active)return;let alive=true,pending=false;
  async function refresh(){if(pending)return;pending=true;try{const next=await displayData('sparklist',{request:{action:'status'}},true);if(alive){setState(next);setError('');if(next.ready&&!previouslyReady.current){window.dispatchEvent(new Event('musicos-spark-ready'));invalidateDisplay('playlist_suggestions');invalidateDisplay('spark_recommendations');}previouslyReady.current=next.ready;}}catch(e){if(alive)setError(errorText(e));}finally{pending=false;}}
  refreshRef.current=refresh;void refresh();
  const changed=(event:Event)=>{const reason=(event as CustomEvent).detail;if(event.type==='musicos-library-changed'||!reason||reason==='sparklist')void refresh();};
  window.addEventListener('musicos-display-invalidated',changed);window.addEventListener('musicos-library-changed',changed);
  return()=>{alive=false;window.removeEventListener('musicos-display-invalidated',changed);window.removeEventListener('musicos-library-changed',changed);};
 },[enabled,active]);
 // Songs from iCloud start preparing on their own, so keep checking until a mix is possible.
 const waiting=enabled&&!!state?.ready&&state.analyzed<2;
 useEffect(()=>{if(!active||!working&&!waiting)return;const timer=setInterval(()=>void refreshRef.current(),working?1500:5000);return()=>clearInterval(timer);},[active,working,waiting]);
 async function run(request:SparkRequest){if(request.action==='remove_model')autoAttempt.current=true;setBusy(true);setError('');try{setState(await call('sparklist',{request}));if(request.action==='remove_model')onChange(false);invalidateDisplay('sparklist');}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 async function install(){if(state?.staged_available){setBusy(true);setError('');try{setState(await installSparkModel());}catch(e){setError(errorText(e));}finally{setBusy(false);}return;}try{const directory=await open({directory:true,multiple:false,title:'Choose the verified Sparklist model folder'});if(typeof directory==='string')await run({action:'install',directory});}catch(e){setError(errorText(e));}}
 const autoAttempt=useRef(false);
 useEffect(()=>{if(!enabled){autoAttempt.current=false;return;}if(model||!active||!state||state.beta===false||state.ready||state.installed||state.installation?.running||state.installation?.error||!state.staged_available||busy||autoAttempt.current)return;autoAttempt.current=true;void install();},[active,enabled,state,busy,model]);
 const installing=!!state?.installation?.running,status=sparkSetupStatus(enabled,state,error);
 const available=state?.available??0,prepared=state?.analyzed??0,analysis=state?.analysis;
 const progress=available?Math.min(1,prepared/available):0;
 async function prepare(action:'start'|'resume'|'pause'){setBusy(true);setError('');try{await call('audio_analysis',{action});invalidateDisplay('sparklist');}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 const installError=error||state?.installation?.error;
 if(model){
  const modelActionsAvailable=native||(import.meta.env.DEV&&new URLSearchParams(location.search).has('sparkSetup'));
  const installed=state?.ready||state?.installed;
  const modelStatus=installing?'Installing':installError||(enabled&&installed&&!state?.ready)?'Needs attention':installed?'Model installed':state?'Not installed':'Checking…';
  return <article className="settings-tile model-card" aria-labelledby="clap-model-heading">
   <header className="model-card-header"><Icon name="Sparklist"/><div><h2 id="clap-model-heading">CLAP for Sparklist</h2><p>Analyzes songs on this device to find tracks with a similar sound.</p></div></header>
   <div className="model-row"><div><strong>LAION larger_clap_general</strong><small>{((state?.download_bytes??281234043)/1_000_000).toFixed(1)} MB · Audio embeddings</small></div><span className="setup-status" role="status">{modelStatus}</span></div>
   {installing&&<progress aria-label="CLAP model installation" max={state?.installation?.total||1} value={state?.installation?.copied??0}/>}
   <div className="model-actions">{installing?<button className="soft-action" disabled={busy} onClick={()=>void run({action:'cancel_install'})}>Cancel installation</button>:<>
    {enabled&&state&&!state.ready&&<button className="sketch-button" disabled={busy||!modelActionsAvailable} onClick={()=>void install()}>{installError?'Retry installation':state.staged_available?'Install included model':'Choose model folder'}</button>}
    {installed&&<button className="soft-action" disabled={busy||!modelActionsAvailable} onClick={()=>void run({action:'remove_model'})}>Remove model</button>}
   </>}</div>
   {!enabled&&!installed&&!installing&&<p>Enable Audio Sparklists in Audio settings before installing.</p>}
   {installError&&<p className="inline-error" role="alert">{installError}</p>}
   <details className="model-details"><summary>Model, storage &amp; details</summary><p>Apache 2.0 · The included model is verified before installation. Prepared-song coverage does not measure recommendation quality.</p>{state?.reason&&<p>{state.reason}</p>}</details>
  </article>;
 }
 return <article className="settings-tile spark-setup" data-enabled={enabled} data-state={status}>
  <header className="spark-setup-header"><div><span className="spark-setup-label"><Icon name="Sparklist"/>Audio mixes</span><h2>Sparklist beta</h2></div><span className="setup-status" role="status">{status}</span></header>
  <div className="spark-setup-layout">
   <div className="spark-setup-art" aria-hidden="true"><div className="spark-setup-cover"><span/><span/><Icon name="Sparklist"/></div><div className="spark-setup-art-label"><Icon name="Song"/><span>From your library</span></div></div>
   <div className="spark-setup-main">
    <ThemedSwitch label="Audio Sparklists" ariaLabel="Experimental audio Sparklist beta" checked={enabled} onChange={onChange}/>
    <p className="spark-setup-description">{enabled?'Prepare your songs once, then create mixes from a song or a mood.':'Your model and prepared songs are kept while this is off.'}</p>
    <ol className="spark-setup-stages" aria-label="Sparklist setup">
     <li data-ready={!!state?.ready}><span className="spark-stage-icon"><Icon name={state?.ready?'Downloaded':'Download'}/></span><div><strong>{installing?'Installing model':state?.ready?'Model installed':'Local model'}</strong></div><button className="soft-action" onClick={onManageModels}>Manage models</button></li>
     <li data-ready={prepared>=2}><span className="spark-stage-icon"><Icon name="Song"/></span><div><strong>{analysis?.paused?'Preparation paused':analysis?.running?'Preparing songs':'Song preparation'}</strong><small>{state?`${prepared} of ${available} songs prepared.`:'Checking your library…'}</small></div>{available>0&&<span className="spark-setup-count">{Math.round(prepared/available*100)}%</span>}</li>
    </ol>
    {enabled&&(analysis?.running||prepared>0)&&<div className="spark-setup-progress"><progress aria-label="Song preparation" max={1} value={progress}/>{analysis?.running&&<small role="status">{analysis.paused?'Paused':'Preparing songs'} · {analysis.processed} / {analysis.total}</small>}</div>}
    {enabled&&state?.ready&&<div className="spark-setup-actions"><button className="spark-primary" disabled={busy||!native} onClick={()=>void prepare(analysis?.running&&!analysis.paused?'pause':analysis?.paused?'resume':'start')}><Icon name={analysis?.running&&!analysis.paused?'pause':'Sparklist'}/>{analysis?.running&&!analysis.paused?'Pause preparation':analysis?.paused?'Resume preparation':'Prepare songs'}</button><small>{prepared>=2?'Prepared songs are ready to use in a Sparklist.':'At least two prepared songs are needed for a mix.'}</small></div>}
    {status==='Needs attention'&&<p className="spark-setup-error" role="alert">{error||'Model setup needs attention. Open Models for details.'}</p>}
   </div>
  </div>
 </article>;
}
