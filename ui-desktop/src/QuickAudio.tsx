import {usePlaybackClock} from './playbackFeed';
import {useEffect,useLayoutEffect,useRef,useState,type CSSProperties} from 'react';
import {call,errorText} from './bridge';
import ThemedSwitch from './ThemedSwitch';
import ListeningPanelHeader from './ListeningPanelHeader';
import {eqConnections} from './eqConnections';
import VolumeControl from './VolumeControl';
import ReverbPad from './ReverbPad';
import {AssetIcon} from './AssetIcon';
import SegmentedControl,{type SegmentedOption} from './SegmentedControl';
import type {AudioQualityInfo,Listening,Playback,Preferences,Stems,Track} from './types';
export const defaultListening:Listening={bands:3,gains3:[0,0,0],gains8:[0,0,0,0,0,0,0,0],eq_headroom:false,speed:1,pitch:0,linked:true,reverb:0,reverb_depth:.5};
const stemOptions:SegmentedOption<Stems>[]=[{value:'mix',label:'Full mix',icon:<AssetIcon name="Album" motion={false}/>},{value:'vocals',label:'Vocals',icon:<AssetIcon name="Artist" motion={false}/>},{value:'instrumental',label:'Instrumental',icon:<AssetIcon name="Song" motion={false}/>}];
function ReverbFrames({fallback}:{fallback:number}){const clock=usePlaybackClock();return <>{(clock.trackId===undefined?fallback:clock.reverbFrames).toLocaleString()}</>;}
export default function QuickAudio({player,preferences,onChange,onVolume,error,theme}:{theme?:CSSProperties;player:Playback;preferences:Preferences;onChange:(p:Preferences)=>void;onVolume:(v:number)=>void;error:string}){
 const panel=useRef<HTMLElement>(null),opener=useRef<HTMLElement|null>(null),[context,setContext]=useState<Track|null>(null),[opened,setOpened]=useState(false),[specs,setSpecs]=useState<AudioQualityInfo|null>(null),[specError,setSpecError]=useState('');
 const playingId=player.track?.id,own=playingId===undefined?undefined:preferences.song_listening?.[playingId];
 const value={...defaultListening,...(own??preferences.listening),bands:preferences.listening?.bands??defaultListening.bands};
 const [applicationLate,setApplicationLate]=useState(false);
 const pending=player.listening_applied===false||(player.applied_reverb!==undefined&&Math.abs(player.applied_reverb-(value.reverb??0))>.001)||(player.applied_reverb_depth!==undefined&&Math.abs(player.applied_reverb_depth-(value.reverb_depth??.5))>.001);
 useEffect(()=>{setApplicationLate(false);if(!pending)return;const timer=setTimeout(()=>setApplicationLate(true),2500);return()=>clearTimeout(timer);},[pending,value.reverb,value.reverb_depth,value.speed,value.pitch]);
 const track=player.track??context;
 const render=player.stem_render;
 const stemStatus=player.ai_stems_active?'AI separation'
  :render?.state==='preparing'?'Quick · Preparing AI…'
  :render?.state==='rendering'?`Quick · AI rendered ${render.seconds}s`
  :render?.state==='ready'?'Quick · Switching to AI…'
  :render?.state==='failed'?'Quick · AI failed'
  :'Quick separation';
 const stemHelp=render?.state==='unavailable'?render.reason
  :render?.state==='failed'?`${render.reason} Switch to Full mix, then select a stem to retry.`
  :render?.state==='preparing'||render?.state==='rendering'?'Pause to let AI finish this song without skipping to the next.'
  :null;
 const update=(patch:Partial<Listening>)=>onChange(own&&playingId!==undefined?{...preferences,song_listening:{...preferences.song_listening,[playingId]:{...value,...patch}}}:{...preferences,listening:{...value,...patch}});
 function scope(song:boolean){if(playingId===undefined||song===!!own)return;const songs={...preferences.song_listening};if(song)songs[playingId]=value;else delete songs[playingId];onChange({...preferences,song_listening:songs});}
 useEffect(()=>{const open=(e:Event)=>{const detail=(e as CustomEvent<{anchor:HTMLElement;track:Track|null}>).detail;opener.current=detail.anchor;setContext(detail.track);setOpened(true);};window.addEventListener('musicos-quick-audio',open);return()=>window.removeEventListener('musicos-quick-audio',open);},[]);
 useLayoutEffect(()=>{if(!opened)return;const node=panel.current;if(!node)return;node.showPopover();const position=()=>{const a=opener.current?.getBoundingClientRect(),b=node.getBoundingClientRect();node.style.left=`${Math.max(8,Math.min(a?.right??innerWidth,b.width+8)>b.width?(a?.right??innerWidth)-b.width:8)}px`;node.style.left=`${Math.max(8,Math.min(parseFloat(node.style.left),innerWidth-b.width-8))}px`;node.style.top=`${Math.max(8,Math.min(a?.bottom??64,innerHeight-b.height-8))}px`;};position();const resize=new ResizeObserver(position);resize.observe(node);window.addEventListener('resize',position);const dismiss=(e:Event)=>{if(e.type==='scroll'&&node.contains(e.target as Node))return;node.hidePopover();setOpened(false);};window.addEventListener('scroll',dismiss,true);window.addEventListener('popstate',dismiss);return()=>{resize.disconnect();window.removeEventListener('resize',position);window.removeEventListener('scroll',dismiss,true);window.removeEventListener('popstate',dismiss);node.hidePopover();};},[opened]);
 useEffect(()=>{if(!opened)return;let alive=true;setSpecs(null);setSpecError('');if(track)void call('audio_specs',{trackId:track.id}).then(s=>{if(alive)setSpecs(s);}).catch(e=>{if(alive)setSpecError(errorText(e));});return()=>{alive=false;};},[opened,track?.id]);
 function speed(n:number){update({speed:n,...value.linked?{pitch:12*Math.log2(n)}:{}});}
 function pitch(n:number){update({pitch:n,...value.linked?{speed:2**(n/12)}:{}});}
 const gains=value.bands===8?value.gains8:value.gains3,eqHeight=value.bands===8?56:60,labels=value.bands===8?['63','125','250','500','1k','2k','4k','8k']:['Bass','Mid','Treble'];
 return <aside style={theme} ref={panel} popover="auto" role="dialog" aria-label="Audio controls" className="quick-audio" onToggle={e=>{if(e.newState==='closed'){setOpened(false);requestAnimationFrame(()=>{if(document.activeElement===document.body||panel.current?.contains(document.activeElement))opener.current?.focus({preventScroll:true});});}}}>
 <ListeningPanelHeader title="Audio" closeLabel="Close audio controls" onClose={()=>panel.current?.hidePopover()} track={track} detail={specs?`${specs.lossless?'Lossless':'Lossy'} · ${specs.format}${specs.sample_rate?` · ${specs.sample_rate/1000} kHz`:''}${specs.bit_depth?` · ${specs.bit_depth}-bit`:''}${specs.channels?` · ${specs.channels===2?'Stereo':specs.channels===1?'Mono':`${specs.channels} channels`}`:''}${specs.bitrate?` · ${specs.bitrate} kbps`:''}`:specError?'Specifications unavailable':track?'Reading specifications…':'Play a song to see specifications'}/>
 <div className="audio-bento" data-bands={value.bands}>
 <section className="audio-volume audio-card"><span className="audio-card-title" aria-hidden="true">Volume</span><VolumeControl value={player.volume} onChange={onVolume}/></section>
 <section className="audio-card audio-reverb"><ThemedSwitch label="Reverb" checked={(value.reverb??0)>0} onChange={enabled=>update({reverb:enabled?.45:0})}/><ReverbPad wet={value.reverb??0} depth={value.reverb_depth??.5} onChange={(reverb,reverb_depth)=>update({reverb,reverb_depth})}/></section>
 <fieldset className="quick-eq audio-card"><legend>Equalizer <small>{value.bands} bands</small></legend><div className="eq-bands"><svg className="eq-connections" viewBox={`0 0 180 ${eqHeight}`} preserveAspectRatio="none" aria-hidden="true"><path d={eqConnections(gains,eqHeight)}/></svg>{labels.map((label,i)=><label key={label}><span>{label}</span><input aria-label={`${label} gain`} style={{'--range-fill':`${((gains[i]??0)+12)/24*100}%`} as CSSProperties} type="range" min="-12" max="12" step="0.5" value={gains[i]??0} onChange={e=>{const next=[...gains];next[i]=Number(e.target.value);update(value.bands===8?{gains8:next}:{gains3:next});}}/><output>{(gains[i]??0)>0?'+':''}{gains[i]??0} dB</output></label>)}</div><ThemedSwitch label="Preserve EQ headroom" labelVisual="Headroom" checked={!!value.eq_headroom} onChange={eq_headroom=>update({eq_headroom})}/></fieldset>
 <section className="audio-card audio-rate"><label className="audio-adjustment"><span>Speed</span><input aria-label="Playback speed" style={{'--range-fill':`${(value.speed-.5)/1.5*100}%`} as CSSProperties} type="range" min="0.5" max="2" step="0.01" value={value.speed} onChange={e=>speed(Number(e.target.value))}/><output>{value.speed.toFixed(2)}×</output></label>
 <label className="audio-adjustment"><span>Pitch</span><input aria-label="Playback pitch" style={{'--range-fill':`${(value.pitch+12)/24*100}%`} as CSSProperties} type="range" min="-12" max="12" step="0.1" value={value.pitch} onChange={e=>pitch(Number(e.target.value))}/><output>{value.pitch.toFixed(1)} st</output></label>
 <div className="audio-link"><ThemedSwitch label="Link pitch & speed" checked={value.linked} onChange={linked=>update({linked,...linked?{pitch:12*Math.log2(value.speed)}:{}})}/></div></section>
 <section className="audio-card audio-stems"><span>Stems {value.stems&&value.stems!=='mix'&&<small>{stemStatus}</small>}</span><SegmentedControl label="Stems" value={value.stems??'mix'} onChange={stems=>update({stems})} options={stemOptions}/>{value.stems&&value.stems!=='mix'&&!player.ai_stems_active&&stemHelp&&<small>{stemHelp}</small>}</section>
 </div>
 <footer><div className="audio-footer-actions"><button onClick={()=>{update({...defaultListening,stems:undefined,bands:value.bands});onVolume(1);}}>Reset audio</button><SegmentedControl className="audio-scope" label="Apply audio controls to" value={own?'song':'all'} onChange={v=>scope(v==='song')} options={[{value:'all',label:'All songs'},{value:'song',label:'This song',disabled:playingId===undefined}]}/></div><small role="status">{error?'Could not apply controls':applicationLate?'Audio controls have not applied.':pending?'Applying audio controls…':''}</small></footer>{applicationLate&&<p role="alert">{player.error??'Playback has not confirmed these settings.'} <button onClick={()=>update({})}>Retry audio controls</button></p>}{error&&<p role="alert">{error}</p>}
 <details className="audio-application-details"><summary><svg className="disclosure-chevron" viewBox="0 0 16 16" aria-hidden="true"><path d="m4 6 4 4 4-4"/></svg>Playback details</summary><dl><div><dt>Audio controls</dt><dd>{pending?'Waiting to apply':'Up to date'}</dd></div><div><dt>Reverb</dt><dd>{Math.round((player.applied_reverb??0)*100)}% room · {Math.round((player.applied_reverb_depth??.5)*100)}% depth</dd></div><div><dt>Revision</dt><dd>{player.applied_listening_revision??'—'} / {player.requested_listening_revision??'—'}</dd></div><div><dt>Processed frames</dt><dd><ReverbFrames fallback={player.reverb_processed_frames??0}/></dd></div></dl></details>
 </aside>;
}
