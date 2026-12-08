import {useLayoutEffect,useState,useSyncExternalStore} from 'react';
import {SOURCE_LOOKAHEAD_MS,sourcePosition,type SourceClock} from './playbackClock';
import {useViewActive} from './ViewScope';

const motionQuery='(prefers-reduced-motion: reduce)';
const subscribeMotion=(change:()=>void)=>{
 const media=matchMedia(motionQuery);
 media.addEventListener('change',change);
 return()=>media.removeEventListener('change',change);
};

export function usePlaybackProgress({clock,position,maximum,draft=null}:{clock?:SourceClock;position:number;maximum:number;draft?:number|null}){
 const active=useViewActive();
 const reduced=useSyncExternalStore(subscribeMotion,()=>matchMedia(motionQuery).matches);
 const [frameTime,setFrameTime]=useState(0);
 const interpolate=clock?.playing&&active&&!reduced&&draft===null&&maximum>0&&clock.speed>0;
 const {receivedAt=0,position:anchor=position,speed=1,correction,trackId}=clock??{};
 useLayoutEffect(()=>{
  if(!interpolate||anchor>=maximum)return;
  const source={receivedAt,position:anchor,speed,correction,playing:true,trackId};
  let frame=requestAnimationFrame(function draw(at){
   setFrameTime(at);
   if(at-receivedAt<SOURCE_LOOKAHEAD_MS&&sourcePosition(source,at)<maximum)frame=requestAnimationFrame(draw);
  });
  return()=>cancelAnimationFrame(frame);
 },[interpolate,receivedAt,anchor,speed,correction,trackId,maximum]);
 const shown=draft??(interpolate?sourcePosition(clock,frameTime):anchor);
 return Math.max(0,Math.min(maximum,shown));
}
