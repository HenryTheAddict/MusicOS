// Development-only native fixture. No profile, account, library scan or audio output.
import React,{useEffect,useState} from 'react';
import {createRoot} from 'react-dom/client';
import {fixtureCall} from '../../src/fixtures';
import {defaultVisualizer,playerShortcut} from '../../src/visualizer';
import {nextPlayerView} from '../../src/PlayerViewCycle';
import {observeInputModality} from '../../src/inputModality';
import {useNativePlayerShortcuts} from '../../src/useNativePlayerShortcuts';
import {usePlaybackFeed} from '../../src/playbackFeed';
import {type Playback,type Preferences} from '../../src/types';
import "../../src/styles.css";
import "../../src/sketch.css";
import "../../src/refinements.css";
import "../../src/controls.css";
import "../../src/settings.css";
import "../../src/management.css";
import "../../src/listeningPolish.css";
import "../../src/desktopConsistency.css";
import "../../src/personalHome.css";
import "../../src/miniPlayer.css";
import "../../src/connectedMotion.css";
import "../../src/listFind.css";
import "../../src/connectedConsistency.css";
import "../../src/interactionPolish.css";
import "../../src/artistOverview.css";
import "../../src/miniPresetPicker.css";
import "../../src/menuPresentation.css";
import "../../src/adaptiveShell.css";
import "../../src/playfulControls.css";
import "../../src/onboarding.css";
const params=new URLSearchParams(location.search),scale=Number(params.get('scale')??100)/100;document.documentElement.style.fontSize=`${16*scale}px`;
const tones:Record<string,string[]>= {light:['#e3a3c7','#17212a','#d4b2ce','#7b1d5c'],dark:['#332636','#eeeeff','#48334e','#ecb6e0'],blue:['#a3d9f0','#152d41','#8fc2de','#247ba0'],extreme:['#000000','#ffffff','#ff00ff','#00ff00']};
const tone=tones[params.get('theme')??'blue']??tones.blue;
const {default:ExpandedPlayer}=await import('../../src/ExpandedPlayer');
const {default:VisualizerPlayer}=await import('../../src/VisualizerPlayer');
const boot=await fixtureCall('bootstrap',{}) as {playback:Playback;preferences:Preferences};
const demoCover=`data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512"><defs><linearGradient id="g"><stop stop-color="#004cbf"/><stop offset="1" stop-color="#e8997c"/></linearGradient></defs><rect width="512" height="512" fill="url(#g)"/><circle cx="256" cy="256" r="130" fill="#cff0ff"/></svg>')}`;
const webPreset=params.has('beatPulse')?'beat-pulse':params.has('movingIcons')?'moving-icons':undefined;
function Fixture(){const [open,setOpen]=useState(false),[view,setView]=useState<'playing'|'queue'|'lyrics'>('playing'),[preferences,setPreferences]=useState({...boot.preferences,visualizer:webPreset?{...defaultVisualizer,preset:webPreset}:defaultVisualizer}),[player,update]=usePlaybackFeed({...boot.playback,queue_entry_ids:boot.playback.queue.map((_,index)=>index+1),is_playing:false,...(webPreset?{position:1.8,audio_levels:[.8,.6,.5]}:{})});
 const depth=params.has('depthFixture');
 const cover=demoCover;
 function skip(step:number){
  if(!player.queue.length)return;
  const index=((player.queue_index??0)+step+player.queue.length)%player.queue.length;
  update({...player,queue_index:index,track:player.queue[index],position:0});
 }
 useEffect(()=>observeInputModality().dispose,[]);
 useEffect(()=>{
  if(!webPreset||!player.is_playing)return;
  let last=performance.now();
  const timer=window.setInterval(()=>{
   const now=performance.now(),elapsed=(now-last)/1000;
   last=now;
   update(current=>({...current,position:current.position+elapsed}));
  },100);
  return ()=>window.clearInterval(timer);
 },[player.is_playing,update]);
 useNativePlayerShortcuts(action=>{if(action==='visualizer')setOpen(v=>!v);else if(action==='panel')setView(nextPlayerView(view));else document.querySelector('#shortcut-result')!.textContent=action;});
 useEffect(()=>{const key=(e:KeyboardEvent)=>{const action=playerShortcut(e);if(!action)return;e.preventDefault();if(action==='visualizer')setOpen(v=>!v);else if(action==='panel')setView(nextPlayerView(view));else document.querySelector('#shortcut-result')!.textContent=action;};window.addEventListener('keydown',key);return()=>window.removeEventListener('keydown',key);},[view]);
 return <>{params.has('retainedPlayer')&&<ExpandedPlayer open={!open} view="lyrics" onView={()=>{}} onClose={()=>{}} player={player} cover={cover} scale={scale} theme={{'--surface-color':'#ffaabb','--ink':'#102030'} as React.CSSProperties} onAction={async()=>{}} onFavorite={()=>{}} items={[]} origin={null} returnFocus={null} onPreviewPlay={async()=>{}} onEditLyrics={()=>{}}/>}<main className="app-shell" style={{padding:24}}><h1>Isolated visualizer check</h1><p>No profile or audio output. The background uses synthetic test features.</p><button onClick={()=>setOpen(true)}>Open visualizer</button><label>Paste check <input aria-label="Paste check"/></label><p id="shortcut-result">No playback commands</p></main>{open&&<VisualizerPlayer open depth={depth} preferences={preferences} onPreferences={p=>setPreferences({...p,visualizer:p.visualizer??defaultVisualizer})} view={view} onView={setView} onClose={()=>setOpen(false)} player={player} cover={cover} scale={scale} bpm={120} theme={{'--surface-color':tone[0],'--ink':tone[1],'--control-surface':tone[2],'--accent':tone[3]} as React.CSSProperties} onAction={async action=>{document.querySelector('#shortcut-result')!.textContent=action.type;if(action.type==='toggle')update({...player,is_playing:!player.is_playing});else if(action.type==='seek')update({...player,position:action.position});else if(action.type==='next'||action.type==='previous')skip(action.type==='next'?1:-1);}} onFavorite={()=>update({...player,track:player.track?{...player.track,favorited:!player.track.favorited}:null})} items={[]} origin={null} returnFocus={null} onPreviewPlay={async()=>{}} onEditLyrics={()=>{}}/>}</>;
}
createRoot(document.getElementById('root')!).render(<Fixture/>);
