import './extensions.css';
import {useCallback,useEffect,useLayoutEffect,useRef,useState,type PointerEvent as ReactPointerEvent} from 'react';
import {native,errorText} from '../bridge';
import {Icon} from '../components';
import {subscribePlaybackClock,currentPlaybackClock} from '../playbackFeed';
import {answerExtension,publicPlayback,type ExtensionContext} from './api';
import ExtensionIcon from './ExtensionIcon';
import {loadExtensions,openExtension,prepareExtension,setTranslatorRunner,useExtensions,useOpenExtension} from './store';
import type {Extension} from './types';

const colorNames={background:'surface-color',surface:'control-surface','surface-hover':'blob-color',text:'ink',muted:'secondary-ink',accent:'accent','accent-text':'accent-ink',border:'control-border'};
export type ExtensionTheme={colors:Record<string,string>;dark:boolean;scale:number};
type Services=Omit<ExtensionContext,'close'>;
type Job={resolve:(lines:string[])=>void;reject:(error:Error)=>void;timer:number};
type Session={port:MessagePort;jobs:Map<number,Job>;next:number};

export function frameUrl(item:Pick<Extension,'id'|'revision'>){
 const base=/Windows/.test(navigator.userAgent)?'http://extension.localhost':'extension://localhost';
 return `${base}/${item.id}/?v=${encodeURIComponent(item.revision)}`;
}
function readTheme(element:Element,dark:boolean,scale:number):ExtensionTheme{
 const style=getComputedStyle(element),colors:Record<string,string>={};
 for(const [name,source] of Object.entries(colorNames)){const value=style.getPropertyValue(`--${source}`).trim();if(value)colors[name]=value;}
 colors['accent-text']??='#ffffff';colors.muted??=colors.text;
 return {colors,dark,scale};
}

function ExtensionFrame({item,shown,services,theme,onSession}:{item:Extension;shown:boolean;services:Services;theme:ExtensionTheme|null;onSession:(id:string,session:Session|null)=>void}){
 const frame=useRef<HTMLIFrameElement>(null),session=useRef<Session|null>(null);
 const [ready,setReady]=useState<Extension|null>(item.needs_compile?null:item),[error,setError]=useState('');
 const live=useRef({services,theme,item});live.current={services,theme,item};
 const {player}=services;
 useEffect(()=>{
  let alive=true;setError('');
  if(!item.needs_compile){setReady(item);return;}
  setReady(null);
  prepareExtension(item).then(next=>{if(alive&&!next.needs_compile)setReady(next);}).catch(reason=>{if(alive)setError(errorText(reason));});
  return()=>{alive=false;};
 },[item.id,item.revision,item.needs_compile]);
 const url=ready&&frameUrl(ready);
 useEffect(()=>{
  if(!url)return;
  const end=()=>{const old=session.current;if(!old)return;session.current=null;old.port.close();for(const job of old.jobs.values()){clearTimeout(job.timer);job.reject(Error('The extension stopped.'));}onSession(item.id,null);};
  const connect=(event:MessageEvent)=>{
   // The frame has no origin of its own, so its window is what identifies it.
   if(event.source!==frame.current?.contentWindow||event.data?.musicos!=='ready')return;
   end();setError('');
   const channel=new MessageChannel(),port=channel.port1,created:Session={port,jobs:new Map(),next:1};
   port.onmessage=({data})=>{
    if(!data||typeof data!=='object')return;
    if(typeof data.method==='string'&&typeof data.id==='number'){
     const {services:now,item:manifest}=live.current;
     answerExtension(manifest,data.method,Array.isArray(data.args)?data.args:[],{...now,close:()=>openExtension(null)})
      .then(value=>port.postMessage({reply:data.id,value}),reason=>port.postMessage({reply:data.id,error:errorText(reason)}));
    }else if(typeof data.translated==='number'){
     const job=created.jobs.get(data.translated);if(!job)return;
     created.jobs.delete(data.translated);clearTimeout(job.timer);
     if(Array.isArray(data.value)&&data.value.every((line:unknown)=>typeof line==='string'))job.resolve(data.value);
     else job.reject(Error(typeof data.error==='string'?data.error.slice(0,300):'The translator sent something unexpected.'));
    }else if(typeof data.failed==='string')setError(data.failed.slice(0,300));
   };
   frame.current!.contentWindow!.postMessage({musicos:'connect'},'*',[channel.port2]);
   session.current=created;
   if(live.current.theme)port.postMessage({event:'theme',value:live.current.theme});
   if(live.current.item.permissions.includes('playback'))port.postMessage({event:'playback',value:publicPlayback(live.current.services.player)});
   onSession(item.id,created);
  };
  window.addEventListener('message',connect);
  return()=>{window.removeEventListener('message',connect);end();};
 },[url,item.id,onSession]);
 useEffect(()=>{if(theme)session.current?.port.postMessage({event:'theme',value:theme});},[theme]);
 const watches=item.permissions.includes('playback');
 useEffect(()=>{if(watches)session.current?.port.postMessage({event:'playback',value:publicPlayback(player)});},[watches,player.track,player.is_playing,player.listening?.speed]);
 useEffect(()=>{
  if(!watches)return;
  // The extension keeps its own clock. A jump or a slow drip corrects it.
  let last=currentPlaybackClock(),sent=performance.now();
  return subscribePlaybackClock(()=>{
   const clock=currentPlaybackClock(),now=performance.now(),expected=last.position+(last.playing?(clock.receivedAt-last.receivedAt)/1000*last.speed:0);
   const jumped=clock.trackId!==last.trackId||Math.abs(clock.position-expected)>.75;last=clock;
   if(!jumped&&now-sent<5000)return;
   sent=now;session.current?.port.postMessage({event:'playback',value:publicPlayback(live.current.services.player)});
  });
 },[watches]);
 return <div className="extension-frame" hidden={!shown}>
  {error&&<p className="inline-error" role="alert">{error}</p>}
  {url&&native&&<iframe key={url} ref={frame} src={url} title={item.name} sandbox="allow-scripts" allow="" referrerPolicy="no-referrer"/>}
  {!native&&<p>Extensions run in the desktop app.</p>}
 </div>;
}

export default function ExtensionHost({services,ready,dark,scale,lookKey}:{ready:boolean;services:Services;dark:boolean;scale:number;lookKey:string}){
 const items=useExtensions(),open=useOpenExtension(),panel=useRef<HTMLElement>(null);
 const [started,setStarted]=useState(false),[needed,setNeeded]=useState<ReadonlySet<string>>(new Set()),[theme,setTheme]=useState<ExtensionTheme|null>(null);
 const sessions=useRef(new Map<string,Session>()),arrivals=useRef(new Map<string,Set<(session:Session)=>void>>()),latest=useRef(items);latest.current=items;
 useEffect(()=>{void loadExtensions();},[]);
 // Background extensions wait for the library, then for launch work to settle.
 useEffect(()=>{if(!ready||started)return;const timer=window.setTimeout(()=>setStarted(true),1500);return()=>clearTimeout(timer);},[ready,started]);
 const onSession=useCallback((id:string,session:Session|null)=>{
  if(!session){sessions.current.delete(id);return;}
  sessions.current.set(id,session);arrivals.current.get(id)?.forEach(resolve=>resolve(session));arrivals.current.delete(id);
 },[]);
 useEffect(()=>{
  setTranslatorRunner(async(id,lines,target)=>{
   if(!latest.current.some(item=>item.id===id&&item.enabled&&item.translator))throw Error('Your lyrics translator is turned off or removed.');
   setNeeded(old=>old.has(id)?old:new Set(old).add(id));
   const session=sessions.current.get(id)??await new Promise<Session>((resolve,reject)=>{
    const waiting=arrivals.current.get(id)??new Set();arrivals.current.set(id,waiting);
    const arrive=(value:Session)=>{clearTimeout(timer);resolve(value);},timer=window.setTimeout(()=>{waiting.delete(arrive);reject(Error('The translator did not start.'));},15_000);
    waiting.add(arrive);
   });
   return new Promise<string[]>((resolve,reject)=>{
    const key=session.next++,timer=window.setTimeout(()=>{session.jobs.delete(key);reject(Error('The translator took too long.'));},90_000);
    session.jobs.set(key,{resolve,reject,timer});
    session.port.postMessage({translate:key,request:{lines,target}});
   });
  });
  return()=>setTranslatorRunner(null);
 },[]);
 const active=!ready?[]:items.filter(item=>item.enabled&&(item.id===open||needed.has(item.id)||(started&&item.background)));
 const shown=active.find(item=>item.id===open),anyActive=active.length>0;
 useLayoutEffect(()=>{
  if(!anyActive)return;
  const read=()=>{if(panel.current)setTheme(old=>{const next=readTheme(panel.current!,dark,scale);return JSON.stringify(old)===JSON.stringify(next)?old:next;});};
  read();
  // Colors fade for 420 ms when the artwork changes, so read where they land.
  const timer=window.setTimeout(read,480);
  return()=>clearTimeout(timer);
 },[anyActive,dark,scale,lookKey]);
 const opener=useRef<HTMLElement|null>(null);
 useEffect(()=>{
  if(!open)return;
  opener.current=document.activeElement as HTMLElement|null;
  panel.current?.querySelector<HTMLButtonElement>('.extension-close')?.focus({preventScroll:true});
  return()=>{if(opener.current?.isConnected&&panel.current?.contains(document.activeElement))opener.current.focus({preventScroll:true});};
 },[open]);
 const [place,setPlace]=useState<{x:number;y:number}|null>(null);
 const drag=(event:ReactPointerEvent<HTMLElement>)=>{
  if(event.button||(event.target as Element).closest('button'))return;
  const node=panel.current!,box=node.getBoundingClientRect(),from={x:event.clientX-box.left,y:event.clientY-box.top};
  event.currentTarget.setPointerCapture(event.pointerId);node.dataset.dragging='true';
  const handle=event.currentTarget,move=(next:PointerEvent)=>setPlace({x:Math.max(8,Math.min(innerWidth-box.width-8,next.clientX-from.x)),y:Math.max(8,Math.min(innerHeight-56,next.clientY-from.y))});
  const stop=()=>{delete node.dataset.dragging;handle.removeEventListener('pointermove',move);handle.removeEventListener('pointerup',stop);handle.removeEventListener('pointercancel',stop);};
  handle.addEventListener('pointermove',move);handle.addEventListener('pointerup',stop);handle.addEventListener('pointercancel',stop);
 };
 const size=typeof shown?.panel==='object'?shown.panel:{};
 return <section ref={panel} className="extension-panel" role="dialog" aria-label={shown?.name??'Extension'} data-open={!!shown||undefined} aria-hidden={!shown||undefined}
  style={{'--panel-width':`${Math.max(240,Math.min(960,size.width??360))}px`,'--panel-height':`${Math.max(160,Math.min(900,size.height??480))}px`,...(place?{left:place.x,top:place.y,right:'auto',bottom:'auto'}:{})} as import('react').CSSProperties}
  onKeyDown={event=>{if(event.key==='Escape'){event.stopPropagation();openExtension(null);}}}>
  <header onPointerDown={drag}>{shown&&<ExtensionIcon icon={shown.icon} image={shown.icon_image}/>}<h2>{shown?.name}</h2><button className="extension-close" tabIndex={shown?0:-1} aria-label={`Close ${shown?.name??'extension'}`} onClick={()=>openExtension(null)}><Icon name="controlClose"/></button></header>
  {active.map(item=><ExtensionFrame key={item.id} item={item} shown={item.id===open} services={services} theme={theme} onSession={onSession}/>)}
 </section>;
}
