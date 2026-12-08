import {createContext,useContext,useEffect,useRef,useState,type ReactNode} from 'react';
import {call,errorText} from './bridge';
import {Cover,Icon,duration} from './components';
import {sourceCorrection,type SourceClock} from './playbackClock';
import {usePlaybackProgress} from './usePlaybackProgress';
import type {Preferences,Track} from './types';
import './songPreview.css';
type Preview=SourceClock&{duration:number};
type Controls={trackId?:number;pending:boolean;toggle:(track:Track)=>void};
const Context=createContext<Controls>({pending:false,toggle:()=>{}});
export function useSongPreview(){return useContext(Context);}
export function PreviewButton({track}:{track:Track}){
 const value=useContext(Context),selected=value.trackId===track.id;
 return <button className="song-preview-action" aria-label={`${selected?'Stop preview of':'Preview'} ${track.title}`} title={selected?'Stop preview':'Preview 30 seconds'} aria-pressed={selected} disabled={!track.available||value.pending&&!selected} onClick={()=>value.toggle(track)}><Icon name={selected?'controlClose':'play'}/></button>;
}
function SongPreviewTray({track,preview,pending,stop}:{track:Track;preview:Preview|null;pending:boolean;stop:()=>void}){
 const maximum=preview?.duration||30;
 const position=usePlaybackProgress({clock:preview??undefined,position:0,maximum});
 return <aside className="song-preview-tray" aria-label="Song preview"><Cover src={track.cover_art_path} trackId={track.id} title={track.album}/><div><strong>{track.title}</strong><small>{pending?'Preparing preview…':`Preview · ${track.artist}`}</small><progress max={maximum} value={position}/></div><span>{duration(maximum-position)}</span><button aria-label="Stop song preview" onClick={stop}><Icon name="controlClose"/></button></aside>;
}
export function SongPreviewProvider({children,active=true,preferences}:{children:ReactNode;active?:boolean;preferences:Preferences}){
 const [track,setTrack]=useState<Track|null>(null),[preview,setPreview]=useState<Preview|null>(null),[pending,setPending]=useState(false),[error,setError]=useState('');
 const intent=useRef(0),alive=useRef(true),rate=useRef(1);
 useEffect(()=>{alive.current=true;return()=>{alive.current=false;intent.current++;void call('audition',{action:'stop'}).catch(()=>{});};},[]);
 async function stop(){intent.current++;setTrack(null);setPreview(null);setPending(false);await call('audition',{action:'stop'}).catch(e=>{if(alive.current)setError(errorText(e));});}
 useEffect(()=>{if(!active&&track)void stop();},[active]);
 async function toggle(next:Track){if(track?.id===next.id){await stop();return;}const token=++intent.current;rate.current=(preferences.song_listening?.[next.id]??preferences.listening)?.speed??1;setTrack(next);setPreview(null);setPending(true);setError('');try{await call('audition',{action:'start',trackId:next.id});}catch(e){if(alive.current&&token===intent.current){setError(errorText(e));setTrack(null);setPending(false);}}}
 useEffect(()=>{if(!track)return;const token=intent.current,began=performance.now();let timer=0,seen=false,cancelled=false;
  const poll=async()=>{try{const result=await call('audition',{action:'status'});if(cancelled||token!==intent.current)return;if(result.preview?.track_id===track.id){seen=true;const {position,duration,preparing}=result.preview;const next={trackId:track.id,position,duration,receivedAt:performance.now(),speed:rate.current,playing:!preparing};setPreview(old=>old?.position===position&&old.playing===next.playing?old:{...next,correction:old?sourceCorrection(old,next,next.receivedAt):0});setPending(preparing);}else if(seen||performance.now()-began>5000){setTrack(null);setPreview(null);setPending(false);if(!seen)setError(result.error??'This song couldn’t be previewed.');return;}}catch(e){if(!cancelled&&token===intent.current){setError(errorText(e));setTrack(null);setPending(false);}return;}if(!cancelled)timer=window.setTimeout(poll,160);};void poll();return()=>{cancelled=true;clearTimeout(timer);};
 },[track]);
 return <Context.Provider value={{trackId:track?.id,pending,toggle:next=>void toggle(next)}}>{children}{track&&<SongPreviewTray track={track} preview={preview} pending={pending} stop={()=>void stop()}/>}
  {error&&<div className="song-preview-error" role="alert">{error}<button aria-label="Dismiss preview error" onClick={()=>setError('')}><Icon name="controlClose"/></button></div>}
 </Context.Provider>;
}
