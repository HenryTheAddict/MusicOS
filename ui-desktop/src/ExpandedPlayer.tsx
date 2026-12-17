import SongChangeNotice from './SongChangeNotice';
import PlayerViewCycle from './PlayerViewCycle';
import{usePlayerHandoff}from'./usePlayerHandoff';
import MotionArtwork from './MotionArtwork';
import {useDepthArtwork} from './depthArtwork';
import {beatOffsets,watchHeart} from './heartVisibility';
import LyricsView,{LiquidScene} from './LyricsView';
import {usePlayerChrome} from './usePlayerChrome';
import {playbackSpace} from './desktopKeyboard';
import './lyrics.css';
import './playerPolish.css';
import {useEffect,useLayoutEffect,useRef,useState,type CSSProperties,type KeyboardEvent as ReactKeyboardEvent} from 'react';
import {Cover,Icon,IconButton,Overflow,type MenuItem} from './components';
import AudioPanel from './AudioPanel';
import FavoriteButton from './FavoriteButton';
import {queuedMixForCurrent} from './playbackPresentation';
import PlaybackProgress from './PlaybackProgress';
import {KeepView} from './ViewScope';
import {animateOwned,cancelOwned} from './presentationMotion';
import {native,errorText} from './bridge';
import {dragWindow} from './windowDrag';
import type {Playback,PlaybackAction} from './types';
export type PlayerView='playing'|'lyrics'|'queue';
export default function ExpandedPlayer({background="flowing",layout="compact",onWindowError=()=>{},open,view,onView,onClose,player,cover,bpm,scale,theme,onAction:performAction,onFavorite,items,origin,returnFocus,visualizerMode=false,visualizerCover=true,visualizerSongName=true,coverPulse=false,depth=false,visualizerControls,visualizerStatus,fullscreenManaged=false,previewTrack,onPreviewPlay,onEditLyrics}:{visualizerMode?:boolean;depth?:boolean;visualizerCover?:boolean;visualizerSongName?:boolean;coverPulse?:boolean;visualizerControls?:import("react").ReactNode;visualizerStatus?:import("react").ReactNode;fullscreenManaged?:boolean;previewTrack?:import("./types").Track|null;onPreviewPlay:()=>Promise<void>;onEditLyrics:(id:number)=>void;background?:"solid"|"flowing";layout?:"wide"|"compact";onWindowError?:(message:string)=>void;returnFocus:HTMLElement|null;open:boolean;view:PlayerView;onView:(view:PlayerView)=>void;onClose:()=>void;player:Playback;cover:string|null;bpm?:number;scale:number;theme:CSSProperties;onAction:(action:PlaybackAction)=>Promise<void>;onFavorite:()=>void;items:MenuItem[];origin:DOMRect|null}){
 const dialog=useRef<HTMLDialogElement>(null),art=useRef<HTMLDivElement>(null),opener=useRef(returnFocus??document.activeElement as HTMLElement|null);
 const chrome=usePlayerChrome(dialog,open);
 const track=player.track,lyricTrack=previewTrack??track,queueEntryId=player.queue_entry_ids?.[player.queue_index??-1];
 const showCover=!visualizerMode||visualizerCover;
 const pulseCover=visualizerMode&&showCover&&coverPulse&&open&&view==='playing'&&!!track;
 const pulse=pulseCover&&player.is_playing&&bpm!==undefined&&Number.isFinite(bpm)&&bpm>=20&&bpm<=400;
 useDepthArtwork(art,art,depth&&open&&showCover&&(!visualizerMode||view!=='queue'),
  pulseCover&&track?{trackId:track.id,entryId:queueEntryId,bpm,offset:beatOffsets.get(track.id)}:undefined);
 const tiltArtwork=(e:React.PointerEvent<HTMLDivElement>)=>{if(e.pointerType==='touch')return;const el=e.currentTarget,r=el.getBoundingClientRect();if(!r.width||!r.height)return;const x=Math.max(-.5,Math.min(.5,(e.clientX-r.left)/r.width-.5)),y=Math.max(-.5,Math.min(.5,(e.clientY-r.top)/r.height-.5));el.style.setProperty('--tilt-x',`${(x*12).toFixed(2)}deg`);el.style.setProperty('--tilt-y',`${(-y*12).toFixed(2)}deg`);el.style.setProperty('--tilt-scale','1.03');};
 const resetTilt=(e:React.PointerEvent<HTMLDivElement>)=>{for(const p of ['--tilt-x','--tilt-y','--tilt-scale'])e.currentTarget.style.removeProperty(p);};
 useEffect(()=>{const node=art.current;if(!pulse||!node)return;return watchHeart(node);},[pulse]);
 const handoff=usePlayerHandoff(dialog,player.track?.id,view,player.queue_entry_ids?.[player.queue_index??-1]);
 const viewOrigin=useRef<DOMRect|null>(null);
 function changeView(next:PlayerView){viewOrigin.current=dialog.current?.querySelector<HTMLElement>('.expanded-playing-view')?.getBoundingClientRect()??null;onView(next);}
 useLayoutEffect(()=>{const node=dialog.current?.querySelector<HTMLElement>('.expanded-playing-view'),from=viewOrigin.current;viewOrigin.current=null;if(!node||!from)return;cancelOwned(node);const to=node.getBoundingClientRect();return animateOwned(node,'player-view-handoff',[{transform:`translate(${from.left-to.left}px,${from.top-to.top}px)`},{transform:'none'}],180);},[view]);
 const menuEscape=useRef(false),visible=useRef(open);visible.current=open;
 // Handle the outer Escape before a retained, inert Radix layer can consume it.
 // Nested menus and an active seek drag own their first Escape.
 useEffect(()=>{
  const escape=(event:KeyboardEvent)=>{
   if(event.key!=='Escape'||event.defaultPrevented||!visible.current)return;
   menuEscape.current=!!document.querySelector('[role=menu]:not([inert])');
   if(menuEscape.current)return;
   if([...document.querySelectorAll('dialog[open]')].at(-1)!==dialog.current)return;
   // Let PlaybackProgress cancel its draft and release pointer capture in place.
   if(event.target instanceof Element&&dialog.current?.contains(event.target)&&
    event.target.matches('.playback-progress[data-scrubbing=true] .seek'))return;
   event.preventDefault();event.stopImmediatePropagation();dismiss.current();
  };
  window.addEventListener('keydown',escape,true);
  return()=>window.removeEventListener('keydown',escape,true);
 },[]);
 const dismiss=useRef(onClose);dismiss.current=onClose;
 useEffect(()=>{const node=dialog.current!;node.showModal();return()=>{node.close();if(opener.current?.isConnected&&!document.querySelector('dialog[open]'))opener.current.focus({preventScroll:true});};},[]);
 useLayoutEffect(()=>{const node=dialog.current;if(!node)return;return animateOwned(node,'expanded-player-presence',open?[{opacity:0,transform:'translateY(4px)'},{opacity:1,transform:'none'}]:[{opacity:1,transform:'none'},{opacity:0,transform:'translateY(4px)'}],open?180:140);},[open]);
 useLayoutEffect(()=>{
  const target=art.current,host=dialog.current;if(!open||!!previewTrack||!origin||!target||!host||matchMedia('(prefers-reduced-motion: reduce)').matches)return;
  let frame=0,image:HTMLImageElement|null=null,cancel:undefined|(()=>void);
  const release=()=>{cancelAnimationFrame(frame);cancel?.();image?.remove();target.style.removeProperty('visibility');};
  frame=requestAnimationFrame(()=>{const source=target.querySelector('img');if(!source?.complete)return;const end=target.getBoundingClientRect();if(!end.width)return;image=source.cloneNode(true) as HTMLImageElement;image.alt='';image.className='expanded-player-transfer';image.setAttribute('aria-hidden','true');Object.assign(image.style,{left:`${end.left}px`,top:`${end.top}px`,width:`${end.width}px`,height:`${end.height}px`});host.append(image);target.style.visibility='hidden';cancel=animateOwned(image,'expanded-player-artwork',[{transform:`translate(${origin.left-end.left}px,${origin.top-end.top}px) scale(${origin.width/end.width})`},{transform:'none'}],320);void Promise.allSettled(image.getAnimations().map(a=>a.finished)).then(release);});
  window.addEventListener('resize',release);window.addEventListener('scroll',release,true);return()=>{window.removeEventListener('resize',release);window.removeEventListener('scroll',release,true);release();};
 },[open]);
 const [animatedArtwork,setAnimatedArtwork]=useState(true);
 const artworkActions:MenuItem[]=[{label:animatedArtwork?'Use still artwork':'Animate artwork',icon:'Album',onSelect:()=>setAnimatedArtwork(v=>!v)},...items];
 const [actionError,setActionError]=useState('');async function onAction(action:PlaybackAction){if(action.type==='next'||action.type==='previous')handoff(action.type==='next'?1:-1);setActionError('');try{await performAction(action);}catch(e){setActionError(errorText(e));}}
 const visualizerTrackKey=track?`${track.id}:${queueEntryId??''}`:'';
 const [visualizerTitleVisible,setVisualizerTitleVisible]=useState(true);
 useLayoutEffect(()=>{
  if(!visualizerMode||!visualizerSongName||!open||!visualizerTrackKey){setVisualizerTitleVisible(true);return;}
  setVisualizerTitleVisible(true);
  const hide=setTimeout(()=>setVisualizerTitleVisible(false),3000);
  return()=>clearTimeout(hide);
 },[visualizerMode,visualizerSongName,open,visualizerTrackKey]);
 const visualizerTitleState=visualizerMode&&track?(visualizerTitleVisible?'visible':'hidden'):undefined;
 const displayedTrack=visualizerMode?track:view==='lyrics'?lyricTrack:track;
 const trackCopy=(!visualizerMode||visualizerSongName)&&<div className="expanded-player-copy" data-visualizer-title={visualizerTitleState} aria-hidden={visualizerTitleState==='hidden'||undefined}>{visualizerMode&&track&&<small>Now playing</small>}<strong>{displayedTrack?.title??'Nothing playing yet'}</strong><span>{displayedTrack?`${displayedTrack.artist} · ${displayedTrack.album}`:'Choose music in Library'}</span>{!visualizerMode&&!previewTrack&&track&&<span className="lyrics-small-heart"><FavoriteButton track={track} bpm={bpm} playing={open&&player.is_playing} onFavorite={onFavorite} label="Favorite playing song"/></span>}</div>;
 const [full,setFull]=useState(false);
 useEffect(()=>{let off:(()=>void)|undefined,alive=true;const update=()=>{if(native)void import('@tauri-apps/api/window').then(async({getCurrentWindow})=>{const value=await getCurrentWindow().isFullscreen();if(alive)setFull(value);});else setFull(!!document.fullscreenElement);};if(native)void import('@tauri-apps/api/window').then(async({getCurrentWindow})=>{const dispose=await getCurrentWindow().onResized(update);if(alive)off=dispose;else dispose();});document.addEventListener('fullscreenchange',update);return()=>{alive=false;off?.();document.removeEventListener('fullscreenchange',update);};},[]);const originalFull=useRef<boolean|null>(null),changedFull=useRef(false);
 useEffect(()=>{if(native)void import('@tauri-apps/api/window').then(async({getCurrentWindow})=>{const w=getCurrentWindow();originalFull.current=await w.isFullscreen();setFull(originalFull.current);});return()=>{if(native&&!fullscreenManaged&&changedFull.current&&originalFull.current!==null)void import('@tauri-apps/api/window').then(({getCurrentWindow})=>getCurrentWindow().setFullscreen(originalFull.current!)).catch(()=>{});};},[]);
 useLayoutEffect(()=>{if(!native||full)return;const host=dialog.current,region=document.querySelector<HTMLElement>('.window-drag-region');if(!host||!region)return;const align=()=>{const box=region.getBoundingClientRect(),top=Math.max(4,box.top+box.height/2-22);host.style.setProperty('--player-titlebar-top',`${top}px`);host.style.setProperty('--player-titlebar-bottom',`${top+44}px`);};align();const observer=new ResizeObserver(align);observer.observe(region);window.addEventListener('resize',align);return()=>{observer.disconnect();window.removeEventListener('resize',align);host.style.removeProperty('--player-titlebar-top');host.style.removeProperty('--player-titlebar-bottom');};},[full,scale]);
 async function toggleFull(){if(!native){if(!document.fullscreenElement)await document.documentElement.requestFullscreen();else await document.exitFullscreen();setFull(!!document.fullscreenElement);return;}try{const {getCurrentWindow}=await import('@tauri-apps/api/window');const w=getCurrentWindow(),value=!(await w.isFullscreen());changedFull.current=true;await w.setFullscreen(value);setFull(value);}catch(e){onWindowError(String(e));}}

 const sceneTheme={...theme,'--player-scene-surface':(theme as Record<string,string>)['--surface-color']??'#17222a'} as CSSProperties;
 const playbackKeyDown=(event:ReactKeyboardEvent<HTMLDialogElement>)=>{
  if(!track||!playbackSpace(event.nativeEvent))return;
  const target=event.target as Element;
  if(target.closest('.lyrics-pane[data-variant=full] .lyric-line')&&document.documentElement.dataset.inputModality!=='pointer')return;
  const surface=target.closest('dialog,[role=dialog],[role=alertdialog],[popover]');
  if(surface&&surface!==event.currentTarget)return;
  event.preventDefault();
  if(!event.repeat)void onAction({type:'toggle'});
 };
 return <dialog ref={dialog} style={sceneTheme} className="expanded-player" data-background={background} data-visualizer={visualizerMode||undefined} data-visualizer-cover={visualizerMode&&!visualizerCover?'hidden':undefined} data-fullscreen={full||undefined} data-layout={layout} data-view={view} data-composition={view==='playing'?'single':'split'} data-chrome={chrome} data-native-titlebar={native&&!full&&/Mac/.test(navigator.platform)||undefined} aria-label="Music player" inert={!open} aria-hidden={!open||undefined} onCancel={event=>{if(event.target!==event.currentTarget||event.defaultPrevented)return;event.preventDefault();if(!menuEscape.current&&!document.querySelector('[role=menu]:not([inert])'))dismiss.current();}} onKeyDownCapture={playbackKeyDown}>
  <div className="expanded-player-windowbar" aria-hidden="true" onMouseDown={event=>dragWindow(event,onWindowError)}/>
  {!visualizerMode&&background==='flowing'&&<LiquidScene active={open} moving playing={player.is_playing} cover={view==='lyrics'&&previewTrack?previewTrack.cover_art_path:cover}/>}<header className="expanded-player-header" inert={chrome==='hidden'} aria-hidden={chrome==='hidden'||undefined}><PlayerViewCycle value={view} onChange={changeView}/>{visualizerControls}<div className="expanded-header-actions"><button className="lyrics-fullscreen" aria-label={full?'Exit full screen':'Full screen'} title={full?'Exit full screen':'Full screen'} onClick={()=>void toggleFull()}><Icon name={full?'exitFullscreen':'fullscreen'}/></button><Overflow items={artworkActions}/><button className="expanded-player-close" aria-label="Close player" onClick={onClose} autoFocus><Icon name="controlClose"/></button></div></header>
  {visualizerStatus}{actionError&&<p className="inline-error" role="alert">{actionError}</p>}<div className="expanded-player-content"><div className="expanded-song-column">
  <KeepView className="expanded-playing-view" active={true}><div className={`expanded-player-art${pulse?' cover-beat':''}`} ref={art} data-tilt={depth&&showCover||undefined} onPointerMove={depth&&showCover?tiltArtwork:undefined} onPointerLeave={depth&&showCover?resetTilt:undefined} data-heart-track={pulse?track?.id:undefined} data-bpm={pulse?bpm:undefined} style={pulse?{'--heart-period':`${60000/bpm!}ms`} as CSSProperties:undefined}><div className="expanded-depth-art"><MotionArtwork trackId={(view==='lyrics'?lyricTrack:track)?.id} priority={3} animated={animatedArtwork}><Cover songArtwork src={view==='lyrics'&&previewTrack?previewTrack.cover_art_path:cover} trackId={view==='lyrics'?lyricTrack?.id:track?.id} title={track?.album??'No music playing'}/></MotionArtwork></div></div>{(!visualizerMode||view==='playing')&&trackCopy}</KeepView>
  </div><KeepView className="expanded-side-view expanded-queue-view" active={view==='queue'}><AudioPanel visualizerSongName={visualizerMode?visualizerSongName:undefined} player={player} scale={scale} theme={theme} presentation="embedded" onAction={onAction} onClose={onClose} onSettings={()=>{}}/></KeepView><KeepView className="expanded-side-view expanded-lyrics-view" active={view==='lyrics'}><LyricsView variant={visualizerMode?'visualizer':'full'} track={lyricTrack??undefined} player={player} active={open} onSeek={position=>onAction({type:'seek',position})} onPlay={onPreviewPlay} onEdit={()=>{if(lyricTrack)onEditLyrics(lyricTrack.id);}}/></KeepView></div>
 <footer className="expanded-player-dock">{visualizerMode&&view==='lyrics'&&track&&trackCopy}{(!visualizerMode||visualizerSongName)&&<SongChangeNotice track={track} cover={cover} entryId={queueEntryId} active={open} visual={!visualizerMode}/>}<div className="expanded-player-progress"><PlaybackProgress djMode={!!player.dj_mode} transition={player.dj_transition} plannedMix={queuedMixForCurrent(player)} revealTime trackId={track?.id} entryId={queueEntryId} position={player.position} duration={track?.duration??0} live={open} seek={async position=>{await onAction({type:'seek',position});}}/></div>
  <div className="expanded-player-controls" inert={chrome==='hidden'} aria-hidden={chrome==='hidden'||undefined}>{previewTrack&&<small>Controls for {track?.title??'current playback'}</small>}
   {visualizerMode&&track&&<div className="visualizer-heart"><FavoriteButton track={track} bpm={bpm} playing={open&&chrome!=='hidden'&&player.is_playing} onFavorite={onFavorite} label="Favorite playing song"/></div>}<div className="expanded-transport"><IconButton name={player.shuffle?'ShuffleON':'ShuffleOFF'} label="Shuffle" pressed={player.shuffle} disabled={!track} onClick={()=>void onAction({type:'shuffle'})}/><IconButton name="prev" label="Previous track" disabled={!track} onClick={()=>void onAction({type:'previous'})}/><span className="expanded-primary-play"><IconButton name={player.is_playing?'pause':'play'} label={player.is_playing?'Pause':'Play'} disabled={!track} onClick={()=>void onAction({type:'toggle'})}/></span><IconButton name="next" label="Next track" disabled={!track} onClick={()=>void onAction({type:'next'})}/><IconButton name={player.repeat==='one'?'RepeatONE':player.repeat==='all'?'RepeatON':'RepeatOFF'} label="Repeat" disabled={!track} onClick={()=>void onAction({type:'repeat'})}/></div>

  </div>
</footer>
 </dialog>;
}
