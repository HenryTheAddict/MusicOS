import {useLayoutEffect,useRef,type RefObject} from 'react';
import {wordGlow} from './lyricWords';

type GlowWord={node:HTMLElement;start:number;end?:number;strength?:number};
/** Lights the sung word itself. A separate glowing copy drifts away from the
 * text whenever the page moves, scrolls or animates. */
export function useLyricGlow(scroll:RefObject<HTMLElement|null>,active:boolean,signature:string,content:unknown){
 const words=useRef<GlowWord[]>([]),time=useRef(0);
 const tick=useRef((at:number)=>{
  time.current=at;
  for(const word of words.current){
   const strength=Math.round(wordGlow(word.start,word.end,at)*100)/100;
   if(strength===word.strength)continue;
   word.strength=strength;
   if(strength)word.node.style.setProperty('--glow-strength',String(strength));else word.node.style.removeProperty('--glow-strength');
  }
 });
 useLayoutEffect(()=>{
  if(!active||!scroll.current||matchMedia('(prefers-reduced-motion: reduce)').matches)return;
  words.current=Array.from(scroll.current.querySelectorAll<HTMLElement>('.lyric-line[data-current=true] .lyric-word'),node=>({
   node,start:Number(node.dataset.wordStart),end:node.dataset.wordEnd===undefined?undefined:Number(node.dataset.wordEnd),
  }));
  tick.current(time.current);
  return()=>{for(const {node} of words.current)node.style.removeProperty('--glow-strength');words.current=[];};
 },[scroll,active,signature,content]);
 return tick.current;
}
