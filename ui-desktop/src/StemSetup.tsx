import {useEffect,useState} from 'react';
import {call,errorText,native} from './bridge';
import {Icon} from './components';
import SegmentedControl from './SegmentedControl';
import {useViewActive} from './ViewScope';
import type {StemModelStatus,StemModelVariant} from './types';

const available=native||(import.meta.env.DEV&&new URLSearchParams(location.search).has('fixture'));
type Action='install'|'cancel'|'remove';
const models={
 mel_band_roformer:{label:'Mel-Band RoFormer',size:464.1,description:'Vocals and instrumental separation (recommended)',source:'phuongnse/mel-roformer-kim-onnx'},
 htdemucs:{label:'HTDemucs · 4 stems',size:180.5,description:'Vocals, drums, bass, and other instruments',source:'timcsy/demucs-web-onnx'},
 htdemucs6s:{label:'HTDemucs · 6 stems',size:258.2,description:'Adds guitar and piano to the instrumental mix',source:'Acapellas/htdemucs-6s-onnx'},
} as const;
const options=(Object.keys(models) as StemModelVariant[]).map(value=>({value,label:models[value].label}));

export default function StemSetup({selected,onSelect}:{selected:StemModelVariant;onSelect:(variant:StemModelVariant)=>void}){
 const [variant,setVariant]=useState(selected);
 const model=models[variant],source=`https://huggingface.co/${model.source}`;
 return <article className="settings-tile model-card" aria-labelledby="stem-model-heading">
  <header className="model-card-header"><Icon name="Song"/><div><h2 id="stem-model-heading">AI stem separation</h2><p>Choose Vocals or Instrumental in Audio controls. Quick separation plays until the selected model's render is ready.</p></div></header>
  <SegmentedControl label="Stem model variant" value={variant} options={options} onChange={setVariant}/>
  <StemVariantSetup key={variant} variant={variant} selected={variant===selected} onSelect={()=>onSelect(variant)}/>
  <details className="model-details"><summary>Model details</summary><p>ONNX inference runs on your CPU. Music files never leave this device.</p><a href={source} onClick={e=>{if(native){e.preventDefault();void call('open_provider',{url:e.currentTarget.href});}}}>Model source ↗</a></details>
 </article>;
}

function StemVariantSetup({variant,selected,onSelect}:{variant:StemModelVariant;selected:boolean;onSelect:()=>void}){
 const active=useViewActive();
 const [state,setState]=useState<StemModelStatus|null>(null),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 useEffect(()=>{
  if(!active||!available||busy)return;
  let alive=true,timer:ReturnType<typeof setTimeout>|undefined;
  const refresh=async()=>{
   try{
    const next=await call('stem_setup',{action:'status',variant});
    if(!alive)return;
    setState(next);
    if(next.running)timer=setTimeout(()=>void refresh(),1500);
   }catch(e){if(alive)setError(errorText(e));}
  };
  void refresh();
  return()=>{alive=false;clearTimeout(timer);};
 },[active,busy,variant]);
 const run=async(action:Action)=>{
  setBusy(true);setError('');
  try{setState(await call('stem_setup',{action,variant}));}
  catch(e){setError(errorText(e));}
  finally{setBusy(false);}
 };
 const model=models[variant];
 const status=!available||state?.supported===false?'Unavailable':state?.running?'Downloading':state?.ready?'Installed':error||state?.error?'Needs attention':!state?'Checking…':'Not installed';
 return <>
  <div className="model-row"><div><strong>{model.description}</strong><small>{model.size} MB{selected?' · Selected for stem separation':''}</small></div><span className="setup-status" role="status">{status}</span></div>
  {state?.running&&<progress aria-label="Stem model download" max={state.total} value={state.downloaded}/>}
  {state?.supported&&<div className="model-actions">{state.running
   ?<button className="soft-action" disabled={busy} onClick={()=>void run('cancel')}>Cancel download</button>
   :state.ready
    ?<>{!selected&&<button className="sketch-button" disabled={busy} onClick={onSelect}>Use {model.label} for stems</button>}<button className="soft-action" disabled={busy} onClick={()=>void run('remove')}>Remove stem model</button></>
    :<button className="sketch-button" disabled={busy} onClick={()=>void run('install')}>{state.error?'Retry download':'Download stem model'}</button>}</div>}
  {(error||state?.error)&&<p className="inline-error" role="alert">{error||state?.error}</p>}
 </>;
}
