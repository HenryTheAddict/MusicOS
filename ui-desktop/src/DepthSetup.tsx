import {displayData,invalidateDisplay,peekDisplayData} from './displayData';
import {useViewActive} from './ViewScope';
import {useEffect,useState} from 'react';
import {call,errorText,native} from './bridge';
import {Icon} from './components';
import SegmentedControl from './SegmentedControl';
import ThemedSwitch from './ThemedSwitch';
import type {DepthStatus,DepthVariant} from './types';
import {openModels} from './modelSettings';
const models={f32:{label:'F32',description:'Full-precision weights',size:99.2},f16:{label:'F16',description:'Half-precision weights',size:49.8}} as const;
const options=[{value:'f32',label:'F32 · 99.2 MB'},{value:'f16',label:'F16 · 49.8 MB'}] satisfies {value:DepthVariant;label:string}[];
const available=native||(import.meta.env.DEV&&new URLSearchParams(location.search).has('fixture'));
const motionAvailable=native||(available&&new URLSearchParams(location.search).has('depthFixture'));

export function DepthToggle({enabled,onChange}:{enabled:boolean;onChange:(enabled:boolean)=>void}){
 const active=useViewActive();
 const [supported,setSupported]=useState(false);
 useEffect(()=>{if(!active||!motionAvailable)return;let alive=true;void displayData('depth_setup',{action:'status'}).then(value=>{if(alive)setSupported(value.supported);}).catch(()=>{});return()=>{alive=false;};},[active]);
 return <div className="depth-setup"><div className="depth-setup-heading"><Icon name="depth"/><ThemedSwitch label="Depth artwork" checked={enabled} disabled={!supported} onChange={onChange}/></div><p>Gives covers a 3D look: point at one and its foreground moves apart from its background. Needs a depth model, which runs on this Mac.</p><button className="soft-action" onClick={()=>openModels()}>Manage models</button></div>;
}

export default function DepthSetup({selected,onSelect}:{selected:DepthVariant;onSelect:(variant:DepthVariant)=>void}){
 const [variant,setVariant]=useState(selected);
 return <article className="settings-tile model-card" aria-labelledby="depth-model-heading">
  <header className="model-card-header"><Icon name="depth"/><div><h2 id="depth-model-heading">Depth Anything V2 Small</h2><p>Creates depth maps for moving artwork. Requires macOS.</p></div></header>
  <SegmentedControl label="Depth model variant" value={variant} options={options} onChange={setVariant}/>
  <DepthVariantSetup key={variant} variant={variant} selected={variant===selected} onSelect={()=>onSelect(variant)}/>
  <details className="model-details"><summary>Model details</summary><p>Apple Core ML conversion · Apache 2.0</p><a href="https://huggingface.co/apple/coreml-depth-anything-v2-small" onClick={e=>{if(native){e.preventDefault();void call('open_provider',{url:e.currentTarget.href});}}}>Model and attribution ↗</a></details>
 </article>;
}

function DepthVariantSetup({variant,selected,onSelect}:{variant:DepthVariant;selected:boolean;onSelect:()=>void}){
 const active=useViewActive();
 const [state,setState]=useState<DepthStatus|null>(()=>peekDisplayData('depth_setup',{action:'status',variant})??null),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 const [statusEpoch,setStatusEpoch]=useState(0);
 useEffect(()=>{if(!active||!available)return;let alive=true,timer:ReturnType<typeof setTimeout>|undefined;
  const refresh=async()=>{try{const value=await displayData('depth_setup',{action:'status',variant},true);if(alive){setState(value);setError('');if(value.running)timer=setTimeout(()=>void refresh(),1500);}}catch(e){if(alive)setError(errorText(e));}};
  void refresh();return()=>{alive=false;clearTimeout(timer);};
 },[active,statusEpoch,variant]);
 const run=async(action:string)=>{setBusy(true);setError('');try{const next=await call('depth_setup',{action,variant});setState(next);invalidateDisplay('depth_setup');setStatusEpoch(n=>n+1);if(selected)window.dispatchEvent(new Event('musicos-depth-ready'));}catch(e){setError(errorText(e));}finally{setBusy(false);}};
 const model=models[variant];
 const status=!available||state?.supported===false?'Unavailable':state?.running?'Downloading':state?.ready?'Installed':error?'Needs attention':!state?'Checking…':'Not installed';
 return <>
  <div className="model-row"><div><strong>{model.label} · {model.description}</strong><small>{model.size} MB{selected?' · Selected for artwork':''}</small></div><span className="setup-status" role="status">{status}</span></div>
  {state?.running&&<progress aria-label={`${model.label} model download`} max={state.total} value={state.downloaded}/>}
  {state?.supported&&<div className="model-actions">{state.running?<button className="soft-action" disabled={busy} onClick={()=>void run('cancel')}>Cancel download</button>:state.ready?<>{!selected&&<button className="sketch-button" disabled={busy} onClick={onSelect}>Use {model.label} for artwork</button>}<button className="soft-action" disabled={busy} onClick={()=>void run('remove')}>Remove depth model</button></>:<button className="sketch-button" disabled={busy} onClick={()=>void run('install')}>{state.error?'Retry download':'Download depth model'}</button>}</div>}
  {(error||state?.error)&&<p className="inline-error" role="alert">{error||state?.error}</p>}
 </>;
}
