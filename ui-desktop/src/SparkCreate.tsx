import {useScrollEdges} from './useScrollEdges';
import './sparklistPolish.css';
import{useViewActive}from'./ViewScope';
import{animateOwned}from'./presentationMotion';
import {resolveArtworkTheme} from './artworkTheme';
import {sparkNames,moodHue,hexHue} from './sparkSuggestions';
import SparkLength from './SparkLength';
import SparkSetup from './SparkSetup';
import SongSelector from './SongSelector';
import {collectionCover} from './CollectionDesign';
import {coverSeed,encodeVibe,parseVibe} from './vibeArtwork';
import {useEffect,useState,useRef,useLayoutEffect,useMemo} from 'react';
import {call,errorText} from './bridge';
import {Cover,Icon,Menu,duration,collectionDuration} from './components';
import {CoverChoice} from './CollectionDesign';
import type {Library,SavedCollection,SparkGeneration,SparkState,Preferences,Track,SparkRefinement,SparkPreview} from './types';
const moods=['Chilled','Energetic','Melancholic','Bright','Focused','Dreamy'];
const defaultTargetCount=25,defaultVariety=50,defaultDiscovery=50;
const flowOptions=[['Auto',null],['Steady','steady'],['Build up','build'],['Wind down','wind_down'],['Wave','wave']] as const;
const tempoOptions=[['Any',null,null],['Slow',null,94],['Mid',95,125],['Fast',125,null]] as const;
type MixSettings=Pick<SparkRefinement,'flow'|'bpm_min'|'bpm_max'|'favorites_only'>;
const presets:{name:string;moods:string[];variety:number;discovery:number;mix:MixSettings}[]=[
 {name:'Late Night',moods:['Dreamy','Chilled'],variety:35,discovery:35,mix:{flow:'wind_down',bpm_max:94}},
 {name:'Deep Focus',moods:['Focused'],variety:25,discovery:40,mix:{flow:'steady',bpm_min:95,bpm_max:125}},
 {name:'High Energy',moods:['Energetic','Bright'],variety:60,discovery:45,mix:{flow:'build',bpm_min:125}},
 {name:'Hidden Gems',moods:['Melancholic','Dreamy'],variety:80,discovery:90,mix:{flow:'wave'}},
];
function mixSettings({flow,bpm_min,bpm_max,favorites_only}:MixSettings):MixSettings {
 return {...(flow?{flow}:{}),...(bpm_min!=null?{bpm_min}:{}),...(bpm_max!=null?{bpm_max}:{}),...(favorites_only?{favorites_only}:{})};
}
function validTempo(bpm:number|undefined){return bpm!==undefined&&Number.isFinite(bpm)&&bpm>=20&&bpm<=400?bpm:undefined;}
function tempoRange({bpm_min:min,bpm_max:max}:MixSettings){
 return min!=null?max!=null?`${min}–${max} BPM`:`${min}+ BPM`:max!=null?`Up to ${max} BPM`:null;
}
function TempoContour({tempos,count}:{tempos:{bpm:number;index:number}[];count:number}){
 const values=tempos.map(({bpm})=>bpm),min=Math.min(...values),range=Math.max(...values)-min;
 const points=tempos.map(({bpm,index})=>`${2+index/(count-1)*76},${range===0?10:18-(bpm-min)/range*16}`).join(' ');
 return <svg className="spark-tempo-contour" viewBox="0 0 80 20" role="img" aria-label="Tempo contour"><polyline points={points} fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"/></svg>;
}
function SparkGlitter(){return <span className="spark-glitter" aria-hidden="true">{Array.from({length:48},(_,i)=>{const angle=i*Math.PI*(3-Math.sqrt(5));return <span key={i} style={{'--star-x':`${Math.cos(angle)*75}cqw`,'--star-y':`${Math.sin(angle)*75}cqh`,'--star-angle':`${angle}rad`,'--star-beats':16+(i%4)*2,'--star-offset':-i*1.5} as import('react').CSSProperties}><Icon name="Sparklist"/></span>;})}</span>;}
export type SparkDraft=Pick<SparkGeneration,'seed'|'mood'|'target_count'>&{refinement:Pick<SparkRefinement,'seed_ids'|'moods'|'variety'|'discovery'>&MixSettings};
function matchesHomeSuggestion(draft:SparkDraft,seed:number){
 const {seed_ids,moods,variety,discovery}=draft.refinement;
 return draft.seed===seed&&seed_ids.length===1&&seed_ids[0]===seed&&draft.mood===null&&moods.length===0&&
  draft.target_count===defaultTargetCount&&variety===defaultVariety&&discovery===defaultDiscovery&&Object.keys(mixSettings(draft.refinement)).length===0;
}
export default function SparkCreate({library,items,onChange,onOpen,onClose,onPlay,onToggle,playingId,isPlaying,tempos,onSetup,onManageModels,preferences,onPreferences,initialSeed,initialDraft}:{initialSeed?:number;initialDraft?:SparkDraft;preferences?:Preferences;onPreferences?:(p:Preferences)=>void;library:Library;items:SavedCollection[];onChange:(items:SavedCollection[])=>void;onOpen:(item:SavedCollection)=>void;onClose:()=>void;onPlay:(ids:number[])=>void|Promise<void>;onToggle?:()=>Promise<void>;playingId?:number;isPlaying?:boolean;tempos?:ReadonlyMap<number,number>;onSetup:(draft:SparkDraft)=>void;onManageModels:(draft:SparkDraft)=>void}){
 const [refinement,setRefinement]=useState<SparkRefinement>({seed_ids:initialSeed===undefined?[]:[initialSeed],moods:[],variety:defaultVariety,discovery:defaultDiscovery,...initialDraft?.refinement,kept:[],excluded_ids:[],more_like:[]});
 const [undo,setUndo]=useState<SparkPreview[]>([]);
 const dragging=useRef<number|null>(null);
 const [targetCount,setTargetCount]=useState(initialDraft?.target_count??defaultTargetCount),[artworkEdited,setArtworkEdited]=useState(false);
 const [workLabel,setWorkLabel]=useState('Working…');
 const [previewStarted,setPreviewStarted]=useState(false);
 const [stage,setStage]=useState<1|2|3>(1);const [choosingSeed,setChoosingSeed]=useState(false);
 const [seed,setSeed]=useState<number|null>(initialDraft?initialDraft.seed:initialSeed??null),[mood,setMood]=useState<string|null>(initialDraft?.mood??null),[state,setState]=useState<SparkState|null>(null),[busy,setBusy]=useState(false),[error,setError]=useState(''),[name,setName]=useState(''),[pickedCover,setChoice]=useState(''),[feedback,setFeedback]=useState<number[]>([]),[variant,setVariant]=useState(0);
 const active=useViewActive(),[statusEpoch,setStatusEpoch]=useState(0),root=useRef<HTMLElement>(null);
 useEffect(()=>{if(!active)return;let alive=true,pending=false,timer=0;const checkingUntil=performance.now()+60000;async function refresh(){if(pending)return;pending=true;try{const s=await call('sparklist',{request:{action:'status'}});if(alive){setState(old=>({...s,preview:s.ready?old?.preview??null:null,generated_artwork:old?.generated_artwork??null}));if(s.installation?.running||s.analysis?.running&&!s.analysis.paused||!s.ready&&s.beta&&performance.now()<checkingUntil)timer=window.setTimeout(refresh,1500);else if(s.ready&&s.analyzed<2)timer=window.setTimeout(refresh,5000);}}catch(e){if(alive)setError(errorText(e));}finally{pending=false;}}void refresh();const changed=()=>{if(!pending)void refresh();};window.addEventListener('musicos-audio-rescanned',changed);window.addEventListener('musicos-spark-ready',changed);return()=>{alive=false;clearTimeout(timer);window.removeEventListener('musicos-audio-rescanned',changed);window.removeEventListener('musicos-spark-ready',changed);};},[active,statusEpoch]);
 useLayoutEffect(()=>{const node=root.current?.querySelector<HTMLElement>(stage===1?'.spark-start-body':'.spark-preview:not([hidden])');const dialog=root.current?.closest('dialog');if(dialog)dialog.scrollTop=0;if(stage>1)root.current?.querySelector<HTMLElement>(stage===3?'.spark-name-field input':'.spark-stage-title')?.focus({preventScroll:true});if(node)return animateOwned(node,'spark-step',[{opacity:.45,transform:'translateY(6px)'},{opacity:1,transform:'none'}],180);},[stage]);
 const autoPreviewPending=useRef(true);
 const canAutoPreview=initialSeed!==undefined&&(!initialDraft||matchesHomeSuggestion(initialDraft,initialSeed))&&
  matchesHomeSuggestion(setupDraft(),initialSeed)&&state?.ready&&state.analyzed>=2&&state.analyzed_ids.includes(initialSeed);
 useEffect(()=>{if(canAutoPreview&&autoPreviewPending.current&&!busy)void preview();},[canAutoPreview,busy]);
 const generation:SparkGeneration={seed,mood,less_like:feedback,variant,target_count:targetCount,refinement};
 function setupDraft():SparkDraft{const {seed_ids,moods,variety,discovery}=refinement;return {seed,mood,target_count:targetCount,refinement:{seed_ids,moods,variety,discovery,...mixSettings(refinement)}};}
 const lookup=useMemo(()=>new Map(library.tracks.map(t=>[t.id,t])),[library.tracks]);
 const selected=seed===null?undefined:lookup.get(seed);
 const tempoId=isPlaying&&playingId!==undefined?playingId:seed??state?.preview?.track_ids[0];
 const bpm=validTempo(tempoId===undefined?undefined:tempos?.get(tempoId));
 const previewTracks=useMemo(()=>(state?.preview?.track_ids??[]).map(id=>lookup.get(id)).filter((t):t is Track=>!!t),[state?.preview,lookup]);
 const previewSeconds=previewTracks.reduce((sum,t)=>sum+t.duration,0),previewArtists=new Set(previewTracks.map(t=>t.artist)).size,previewAlbums=new Set(previewTracks.map(t=>`${t.artist}:${t.album}`)).size;
 const previewTempos=previewTracks.flatMap((track,index)=>{const bpm=validTempo(tempos?.get(track.id));return bpm===undefined?[]:[{bpm,index}];});
 const averageTempo=previewTempos.length?Math.round(previewTempos.reduce((sum,track)=>sum+track.bpm,0)/previewTempos.length):null;
 const previewSettings=state?.preview?.configuration.refinement??refinement;
 const activeFlow=previewSettings.flow?flowOptions.find(([,flow])=>flow===previewSettings.flow)?.[0]:null;
 const activeTempo=tempoRange(previewSettings);
 // Until the songs exist, the cover is drawn from the choices made so far.
 const draftCover=useMemo(()=>{
  const mix=JSON.stringify([refinement.seed_ids,refinement.moods,refinement.variety,refinement.discovery,mixSettings(refinement)]),number=coverSeed(mix);
  const tempo=refinement.bpm_min!=null&&refinement.bpm_max!=null?(refinement.bpm_min+refinement.bpm_max)/2:refinement.bpm_min??refinement.bpm_max??105;
  const energy=mood==='Energetic'?.9:mood==='Bright'?.7:mood==='Chilled'||mood==='Dreamy'?.3:.5;
  return encodeVibe({version:3,hue:mood?moodHue[mood]??28:[28,12,160,200,345][number%5],energy,shape:1,seed:number,variant:0,tempo});
 },[refinement,mood]);
 const choice=pickedCover||draftCover;
 const previewCover=useMemo(()=>collectionCover(choice),[choice]);
 const previewPlaying=previewStarted&&isPlaying&&playingId!==undefined&&!!state?.preview?.track_ids.includes(playingId);
 const enough=(state?.analyzed??0)>=2;
 const review=useRef<HTMLOListElement>(null),startBody=useRef<HTMLDivElement>(null),saveForm=useRef<HTMLFormElement>(null);useScrollEdges(review,active&&stage===2,state?.preview);useScrollEdges(startBody,active&&stage===1,state?.ready);useScrollEdges(saveForm,active&&stage===3,state?.preview);
 const hue=mood?moodHue[mood]??null:null;
 const activePreset=presets.find(p=>p.moods.join()===refinement.moods.join()&&p.variety===refinement.variety&&p.discovery===refinement.discovery&&JSON.stringify(mixSettings(p.mix))===JSON.stringify(mixSettings({...refinement,favorites_only:undefined})))?.name;
 const suggestions=sparkNames(selected?.title,mood,parseVibe(choice)?.hue);
 function naming(){setStage(3);}
 async function listen(){if(busy||!state?.preview)return;setWorkLabel("Opening the preview…");setBusy(true);setError('');try{if(previewStarted&&playingId!==undefined&&state.preview.track_ids.includes(playingId)&&onToggle)await onToggle();else {await onPlay(state.preview.track_ids);setPreviewStarted(true);}}catch(e){setError(`Could not play this preview. ${errorText(e)}`);}finally{setBusy(false);}}
 async function seedColors(){if(!selected)return;setWorkLabel('Choosing cover colors…');setArtworkEdited(true);setBusy(true);setError('');try{const palette=await resolveArtworkTheme([selected.cover_art_path],selected.id),art=parseVibe(choice);if(!palette||!art)throw new Error('Cover colors are unavailable. Try sound or mood colors.');const hue=hexHue(palette.palette.accent);if(hue!==null)setChoice(encodeVibe({...art,version:3,hue}));}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 function artworkColors(source:'sound'|'mood'){setArtworkEdited(true);const art=parseVibe(choice);if(source==='sound'&&state?.generated_artwork)setChoice(state.generated_artwork);else if(art&&mood)setChoice(encodeVibe({...art,version:3,hue:moodHue[mood]??art.hue}));}
 async function analyzeLibrary(){setWorkLabel('Preparing songs…');setBusy(true);setError('');try{await call('audio_analysis',{action:'start'});setStatusEpoch(n=>n+1);}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 function invalidate(){autoPreviewPending.current=false;if(!artworkEdited)setChoice('');setState(s=>s?{...s,preview:null}:s);setPreviewStarted(false);setUndo([]);}
 function updateMix(settings:MixSettings,preset?:typeof presets[number]){
  const {flow,bpm_min,bpm_max,favorites_only,...rest}=refinement;
  if(preset)setMood(preset.moods[0]);
  setRefinement({...rest,...(preset?{moods:preset.moods,variety:preset.variety,discovery:preset.discovery}:{}),...mixSettings({flow,bpm_min,bpm_max,favorites_only,...settings})});
  invalidate();
 }
 function remember(){if(state?.preview)setUndo(old=>[...old.slice(-19),structuredClone(state.preview!)]);}
 function accept(next:SparkState){
  setState(next);
  if(next.preview){const config=next.preview.configuration;setRefinement(config.refinement??refinement);setFeedback(config.less_like);setVariant(config.variant);}
  setPreviewStarted(false);
 }
 function editPreview(ids:number[],next:SparkRefinement){
  if(!state?.preview)return;
  remember();
  next={...next,kept:next.kept.filter(k=>ids.includes(k.track_id)).map(k=>({...k,position:ids.indexOf(k.track_id)}))};
  setRefinement(next);
  setState({...state,preview:{...state.preview,track_ids:ids,configuration:{...generation,refinement:next}}});
 }
 function restore(){
  const previous=undo.at(-1);if(!previous||!state)return;
  setUndo(old=>old.slice(0,-1));setState({...state,preview:previous});
  setRefinement(previous.configuration.refinement??refinement);setFeedback(previous.configuration.less_like);setVariant(previous.configuration.variant);setPreviewStarted(false);
 }
 function moveSong(from:number,to:number){
  if(!state?.preview||from===to||to<0||to>=previewTracks.length)return;
  const ids=[...state.preview.track_ids];const [id]=ids.splice(from,1);ids.splice(to,0,id);editPreview(ids,refinement);
 }
 async function replaceSong(id:number){
  if(busy||!state?.preview)return;
  setBusy(true);setWorkLabel('Replacing this song…');setError('');
  try{const next=await call('sparklist',{request:{action:'replace',generation,preview:state.preview,track_id:id}});remember();accept(next);}
  catch(e){setError(errorText(e));}finally{setBusy(false);}
 }
 async function moreLike(id:number){
  const next={...refinement,more_like:[...new Set([...refinement.more_like,id])].slice(-32)};
  await preview(true,undefined,next);
 }
 async function choose(){if(busy)return;autoPreviewPending.current=false;setWorkLabel("Choosing a starting song…");setBusy(true);setError('');try{const next=await call('sparklist',{request:{action:'choose'}});setSeed(next.chosen_id);setFeedback([]);setVariant(0);if(next.chosen_id!==null){const generated=await call('sparklist',{request:{action:'preview',generation:{seed:next.chosen_id,mood,less_like:[],variant:0,target_count:targetCount,refinement:{...refinement,seed_ids:[next.chosen_id],kept:[]}}}});setRefinement(generated.preview?.configuration.refinement??{...refinement,seed_ids:[next.chosen_id!]});setState(generated);setPreviewStarted(false);if(generated.generated_artwork&&!artworkEdited)setChoice(generated.generated_artwork);setStage(2);}else setState(next);}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 async function preview(regenerate=false,lessLike?:number,options=refinement){if(busy)return;autoPreviewPending.current=false;setWorkLabel(lessLike!==undefined?'Refining your mix…':regenerate?'Finding another sequence…':'Finding songs with a similar sound…');setBusy(true);setError('');const nextFeedback=lessLike===undefined?feedback:[...new Set([...feedback,lessLike])];const nextVariant=regenerate?variant+1:variant;try{const next=await call('sparklist',{request:{action:'preview',generation:{...generation,less_like:nextFeedback,variant:nextVariant,refinement:{...options,kept:options.kept.filter(k=>k.track_id!==lessLike)}}}});remember();accept(next);if(next.generated_artwork&&!artworkEdited)setChoice(next.generated_artwork);setStage(2);setFeedback(nextFeedback);setVariant(nextVariant);}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 async function save(){if(busy)return;setWorkLabel("Saving your Sparklist…");setBusy(true);setError('');try{const next=await call('sparklist',{request:{action:'save',name,artwork_choice:choice,generation,preview:state?.preview??undefined}});onChange(next.items);const added=next.items.find(c=>!items.some(old=>old.id===c.id));if(added)onOpen(added);onClose();}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 return <section ref={root} className="spark-create-content" style={{'--spark-color':hue===null?'var(--accent)':`hsl(${hue} 70% 60%)`,'--spark-beat':`${bpm===undefined?.6:60/bpm}s`} as import('react').CSSProperties} data-tempo-source={bpm===undefined?'ambient':'analyzed'} data-bpm={bpm} data-stage={stage} data-active={active} aria-busy={busy}>
 <div className="spark-composer-atmosphere" aria-hidden="true"><SparkGlitter/></div>
 <header className="spark-composer-heading"><div><h2 className="spark-stage-title" tabIndex={-1}>{stage===1?'Create Sparklist':stage===2?'Preview Sparklist':'Save Sparklist'}</h2></div><button className="spark-icon-action" aria-label="Close Sparklist creator" onClick={onClose}><Icon name="controlClose"/></button></header>
 <nav className="spark-stages" aria-label="Sparklist creation steps">{['Choose songs','Preview','Name & save'].map((label,i)=><button key={label} aria-label={`Step ${i+1}: ${label}`} disabled={busy||(i>0&&!state?.preview)} aria-current={stage===i+1?'step':undefined} data-done={stage>i+1||undefined} onClick={()=>setStage((i+1) as 1|2|3)}><span>{i+1}</span>{label}</button>)}</nav>
 <div className="spark-build-status" data-working={busy} role="status"><Icon name={busy?'sync':'Sparklist'}/><div><strong>{busy?workLabel:state?.ready?`${state.analyzed} songs ready`:state&&!state.beta?'Sparklists are off':'Preparing Sparklists'}</strong>{state?.analysis?.running&&<small>{state.analysis.paused?'Analysis paused':`${state.analysis.processed} of ${state.analysis.total} songs prepared`}</small>}</div>{state?.analysis?.running&&<progress aria-label="Song preparation" max={state.analysis.total||1} value={state.analysis.processed}/>}</div>
 <div ref={startBody} className="spark-start-body scroll-edges" hidden={stage!==1}>
  <aside className="spark-start-art" aria-hidden="true"><div className="spark-artwork-sleeve"><img src={previewCover} alt=""/></div><strong>{activePreset??(refinement.moods.length?refinement.moods.join(" + "):"New Sparklist")}</strong><span>{targetCount} songs</span></aside><div className="spark-start-controls"><section className="spark-source-group"><div className="spark-section-label"><h3>Starting song</h3><span>Optional</span></div><div className="spark-seed-row"><button className="spark-seed-toggle" aria-label={selected?'Add starting song':'Select song'} aria-haspopup="dialog" aria-expanded={choosingSeed} disabled={busy||refinement.seed_ids.length>=3} onClick={()=>setChoosingSeed(true)}>{selected?<><Cover songArtwork trackId={selected.id} src={selected.cover_art_path} title={selected.title}/><span><small>Starting from</small><strong>{selected.title}</strong><small>{selected.artist}</small></span></>:<><span className="spark-seed-placeholder"><Icon name="Song"/></span><span><strong>Select song</strong><small>Choose from your library</small></span></>}<Icon name="search"/></button>{selected&&<button className="spark-icon-action" aria-label="Clear starting song" disabled={busy} onClick={()=>{setSeed(null);setRefinement({...refinement,seed_ids:[],kept:[]});invalidate();}}><Icon name="controlClose"/></button>}</div></section>
  {choosingSeed&&<SongSelector tracks={library.tracks} selected={seed} onClose={()=>setChoosingSeed(false)} onSelect={id=>{
   if(refinement.seed_ids.includes(id)){setChoosingSeed(false);return;}
   const ids=refinement.seed_ids.length? [...refinement.seed_ids,id].slice(0,3):[id];
   setSeed(ids[0]);setRefinement({...refinement,seed_ids:ids,kept:[]});invalidate();setChoosingSeed(false);
  }}/>}
  {refinement.seed_ids.length>0&&<div className="spark-seed-chips">{refinement.seed_ids.map(id=><button key={id} disabled={busy} onClick={()=>{
   const ids=refinement.seed_ids.filter(value=>value!==id);setSeed(ids[0]??null);setRefinement({...refinement,seed_ids:ids});invalidate();
  }} aria-label={`Remove starting song ${lookup.get(id)?.title??id}`}><Cover src={lookup.get(id)?.cover_art_path} title=""/><span>{lookup.get(id)?.title}</span><Icon name="controlClose"/></button>)}</div>}
  <fieldset className="spark-mix-chips spark-presets"><legend>Quick presets</legend>{presets.map(preset=><button key={preset.name} aria-pressed={activePreset===preset.name} style={{'--mood-color':`hsl(${moodHue[preset.moods[0]]} 70% 62%)`} as import('react').CSSProperties} disabled={busy} onClick={()=>updateMix({flow:null,bpm_min:null,bpm_max:null,...preset.mix},preset)}>{preset.name}</button>)}</fieldset>
  <fieldset className="spark-moods"><legend>Mood</legend>{moods.map(value=><button key={value} style={{'--mood-color':`hsl(${moodHue[value]} 70% 62%)`} as import('react').CSSProperties} disabled={busy} aria-pressed={refinement.moods.includes(value)} onClick={()=>{
   const next=refinement.moods.includes(value)?refinement.moods.filter(m=>m!==value):[...refinement.moods,value].slice(-2);
   setMood(next[0]??null);setRefinement({...refinement,moods:next});invalidate();
  }}><span className="spark-mood-dot" aria-hidden="true"/>{value}</button>)}</fieldset>
  <fieldset className="spark-mix-chips"><legend>Mix flow</legend>{flowOptions.map(([label,flow])=><button key={label} disabled={busy} aria-pressed={(refinement.flow??null)===flow} onClick={()=>updateMix({flow})}>{label}</button>)}</fieldset>
  <fieldset className="spark-mix-chips"><legend>Tempo</legend>{tempoOptions.map(([label,bpm_min,bpm_max])=><button key={label} disabled={busy} aria-pressed={(refinement.bpm_min??null)===bpm_min&&(refinement.bpm_max??null)===bpm_max} onClick={()=>updateMix({bpm_min,bpm_max})}>{label}</button>)}</fieldset>
  <button className="spark-favorites-only" disabled={busy} aria-pressed={!!refinement.favorites_only} onClick={()=>updateMix({favorites_only:!refinement.favorites_only})}>Favorites only</button>
  {refinement.kept.length>0&&<fieldset className="spark-mix-chips"><legend>Kept songs</legend>{refinement.kept.map(({track_id,position})=><button key={track_id} disabled={busy} aria-label={`Unkeep ${lookup.get(track_id)?.title??track_id}`} onClick={()=>{
   const next={...refinement,kept:refinement.kept.filter(k=>k.track_id!==track_id)};
   setError('');
   if(state?.preview)editPreview(state.preview.track_ids,next);
   else setRefinement(next);
  }}>{position+1}. {lookup.get(track_id)?.title??track_id} <span aria-hidden="true">×</span></button>)}</fieldset>}
  <SparkLength value={targetCount} disabled={busy} onChange={value=>{setTargetCount(value);invalidate();}}/>
  <div className="spark-refinement-controls"><label>Variety <output>{refinement.variety}%</output><input type="range" aria-label="Variety" style={{'--range-fill':`${refinement.variety}%`} as import('react').CSSProperties} min="0" max="100" value={refinement.variety} disabled={busy} onChange={e=>{setRefinement({...refinement,variety:Number(e.target.value)});invalidate();}}/></label>
  <label>Familiar ↔ Discovery <output>{refinement.discovery}%</output><input type="range" aria-label="Familiar to Discovery" style={{'--range-fill':`${refinement.discovery}%`} as import('react').CSSProperties} min="0" max="100" value={refinement.discovery} disabled={busy} onChange={e=>{setRefinement({...refinement,discovery:Number(e.target.value)});invalidate();}}/></label></div>
  {state&&!state.ready&&(preferences&&onPreferences?<SparkSetup onManageModels={()=>onManageModels(setupDraft())} enabled={!!preferences.sparklist_beta} onChange={sparklist_beta=>onPreferences({...preferences,sparklist_beta})}/>:<div className="spark-availability"><p>Prepare your music to make Sparklists.</p><button onClick={()=>onSetup(setupDraft())}>Open model setup</button></div>)}
  {state?.ready&&!enough&&<div className="spark-model-note"><p>Prepare at least two songs to make a mix. {state.analyzed} ready so far.</p><button disabled={busy} onClick={()=>void analyzeLibrary()}>Analyze library</button></div>}
  {state?.ready&&seed!==null&&!state.analyzed_ids.includes(seed)&&<div className="spark-model-note"><p>This starting song needs preparation.</p><button disabled={busy} onClick={()=>{setWorkLabel('Preparing your starting song…');setBusy(true);void call('audio_analysis',{action:'analyze_seed',ids:[seed!]}).then(()=>setError('')).catch(e=>setError(errorText(e))).finally(()=>setBusy(false));}}>Analyze starting song</button><small>{state.analysis?.paused?'Analysis is paused.':state.analysis?.running?`${state.analysis.processed} of ${state.analysis.total} prepared`:'Your starting song will be prioritized.'}</small>{state.analysis?.paused&&<button onClick={()=>void call('audio_analysis',{action:'resume'}).then(()=>setStatusEpoch(n=>n+1)).catch(e=>setError(errorText(e)))}>Resume analysis</button>}</div>}
 </div></div>
 {stage===1&&<footer className="spark-step-footer spark-create-primary"><button className="sketch-button spark-advance" disabled={busy||!state?.ready||!enough||(seed===null&&!mood)||refinement.seed_ids.some(id=>!state.analyzed_ids.includes(id))} onClick={()=>void preview()}><Icon name="Sparklist"/>Preview Sparklist</button><button className="spark-soft-action" disabled={busy||!state?.ready||!enough} onClick={()=>void choose()}><Icon name="Sparklist"/>Choose for me</button></footer>}
 {state?.preview&&<section hidden={stage===1} className="spark-preview" aria-label="Sparklist preview">
  <div className="spark-mix-layout"><aside className="spark-mix-summary"><div className="spark-generated-cover spark-artwork-sleeve">{previewCover&&<img src={previewCover} alt="Sparklist cover artwork"/>}</div><h3>{selected?`More like ${selected.title}`:mood?`${mood} listening`:'Sparklist preview'}</h3><p>{previewTracks.length} {previewTracks.length===1?'song':'songs'} · {collectionDuration(previewSeconds)}</p><small className="spark-mix-stats"><span>{previewArtists} artists · {previewAlbums} albums</span>{averageTempo!==null&&<span className="spark-mix-tempo">{averageTempo} BPM avg.{previewTempos.length>=3&&<TempoContour tempos={previewTempos} count={previewTracks.length}/>}</span>}</small>{stage===2&&<button aria-label={previewPlaying?'Pause preview':'Listen to preview'} disabled={busy} className="spark-preview-play" onClick={()=>void listen()}><Icon name={previewPlaying?'pause':'play'}/><span>{previewPlaying?'Pause preview':'Listen to preview'}</span></button>}{(activeFlow||activeTempo||previewSettings.favorites_only)&&<div className="spark-mix-pills" aria-label="Active refinements" role="group">{activeFlow&&<span>{activeFlow}</span>}{activeTempo&&<span>{activeTempo}</span>}{previewSettings.favorites_only&&<span>Favorites only</span>}</div>}</aside>
  <div className="spark-mix-workspace"><div hidden={stage!==2} className="spark-track-review"><header><h3>In this mix</h3><div className="spark-review-tools"><button className="spark-soft-action" disabled={busy||!undo.length} onClick={restore}>Undo</button><button className="spark-soft-action" disabled={busy} onClick={()=>void preview(true)}><Icon name="sync"/>Regenerate</button></div></header>{state.preview.track_ids.length<targetCount&&<p className="editor-hint" role="status">{state.preview.track_ids.length} of {targetCount} requested songs available. {refinement.favorites_only?'Favorite more prepared songs or turn off Favorites only for a longer mix.':'Prepare more music or clear feedback for a longer mix.'}</p>}{state.preview.analyzed<state.preview.available&&<details className="spark-preview-coverage"><summary>Some songs are still preparing</summary><p>This mix uses {state.preview.analyzed} of {state.preview.available} available songs.</p></details>}<ol ref={review} className="spark-preview-list scroll-edges">{previewTracks.map((track,index)=>{
 const kept=refinement.kept.some(k=>k.track_id===track.id);
 const trackTempo=validTempo(tempos?.get(track.id));
 return <li key={track.id} data-playing={previewStarted&&track.id===playingId||undefined} draggable={!busy} onDragStart={event=>{dragging.current=index;event.dataTransfer.effectAllowed='move';event.dataTransfer.setData('text/plain',String(index));}} onDragEnd={()=>{dragging.current=null;}} onDragOver={event=>{if(dragging.current!==null)event.preventDefault();}} onDrop={event=>{event.preventDefault();if(dragging.current!==null)moveSong(dragging.current,index);dragging.current=null;}}>
  <span className="spark-track-number">{index+1}</span><Cover src={track.cover_art_path} title={track.album}/>
  <span className="spark-track-copy"><strong>{track.title}</strong><small>{track.artist}</small>{trackTempo!==undefined&&<span className="spark-track-bpm">{Math.round(trackTempo)} BPM</span>}</span><span className="spark-track-time">{duration(track.duration)}</span>
  <div className="spark-row-actions"><button className="spark-keep" aria-pressed={kept} disabled={busy} onClick={()=>editPreview(state.preview!.track_ids,{...refinement,kept:kept?refinement.kept.filter(k=>k.track_id!==track.id):[...refinement.kept,{track_id:track.id,position:index}]})}>{kept?'Kept':'Keep'}</button>
  <Menu triggerClassName="spark-row-menu" label={`Refine ${track.title}`} items={[
   {label:'Replace song',icon:'sync',disabled:busy,onSelect:()=>void replaceSong(track.id)},
   {label:'More like this',icon:'Plus',disabled:busy,onSelect:()=>void moreLike(track.id)},
   {label:'Less like this',icon:'Song',disabled:busy,onSelect:()=>void preview(true,track.id)},
   {label:'Move up',icon:'Back',disabled:busy||index===0,onSelect:()=>moveSong(index,index-1)},
   {label:'Move down',icon:'Back',disabled:busy||index===previewTracks.length-1,onSelect:()=>moveSong(index,index+1)},
   {label:'Remove song',icon:'controlClose',disabled:busy,onSelect:()=>editPreview(state.preview!.track_ids.filter(id=>id!==track.id),{...refinement,excluded_ids:[...refinement.excluded_ids,track.id]})},
  ]}><Icon name="3dots_(nocircle)"/></Menu></div>
 </li>;
})}</ol></div>
   <form ref={saveForm} className="scroll-edges" id="spark-save-form" hidden={stage!==3} onSubmit={e=>{e.preventDefault();void save();}}><label className="spark-name-field">Name<input value={name} required maxLength={120} onChange={e=>setName(e.target.value)} placeholder="Name your Sparklist"/></label><div className="spark-name-suggestions" role="group" aria-label="Suggested names">{suggestions.map(suggestion=><button key={suggestion} type="button" onClick={()=>setName(suggestion)}>{suggestion}</button>)}</div><h3>Cover artwork</h3><CoverChoice spark value={choice} onChange={value=>{setArtworkEdited(true);setChoice(value);}}/><details className="spark-artwork-details"><summary>Fine-tune cover colors</summary><button type="button" disabled={busy} onClick={()=>{setArtworkEdited(true);const art=parseVibe(choice);if(art)setChoice(encodeVibe({...art,version:3,variant:(art.variant+1)>>>0}));else setChoice(`auto/${1+(Number(choice.split('/')[1]??0)%9)}`);}}><Icon name="sync"/>Regenerate artwork</button>{parseVibe(choice)&&<div className="spark-artwork-sources" role="group" aria-label="Artwork colors"><button type="button" disabled={busy} onClick={()=>artworkColors('sound')}>Sound colors</button><button type="button" disabled={busy||!mood} onClick={()=>artworkColors('mood')}>Mood colors</button><button type="button" disabled={busy||!selected} onClick={()=>void seedColors()}>Seed cover colors</button></div>}{state.generated_artwork&&<button type="button" onClick={()=>setChoice(state.generated_artwork!)}>Use sound-derived artwork</button>}</details></form>
  </div></div>
  <footer className="spark-step-footer"><button className="spark-soft-action" disabled={busy} onClick={()=>setStage(stage===2?1:2)}><Icon name="Back"/>{stage===2?'Edit selection':'Back to preview'}</button>{stage===2?<button key="next" type="button" disabled={busy} className="sketch-button spark-advance" onClick={naming}>Name &amp; save<Icon name="Enter"/></button>:<button key="save" type="submit" form="spark-save-form" className="sketch-button spark-advance" disabled={busy||!name.trim()||!state.preview?.track_ids.length}><Icon name="Sparklist"/>{busy?'Saving…':'Save Sparklist'}</button>}</footer>
 </section>}
 {error&&<p className="spark-inline-error" role="alert">{error}</p>}
 </section>;
}
