import {useEffect} from 'react';

const pressable='button,[role=button],a[href],summary';
/** Small controls travel further than wide rows, so every press moves a few pixels. */
export function pressScale(width:number,height:number){return Math.min(.985,Math.max(.88,1-5/Math.max(width,height,1)));}

/**
 * One press response for the whole app. `scale` runs on the compositor, so it
 * keeps the display's refresh rate while a click also changes the page. A quick
 * tap still travels down before it settles, and releasing early never jumps.
 */
export function usePressMotion(){
 useEffect(()=>{
  let held:{node:HTMLElement;to:number;press:Animation}|null=null;
  const release=()=>{
   if(!held)return;
   const {node,to,press}=held;held=null;
   if(!node.isConnected){press.cancel();return;}
   const from=Number.parseFloat(getComputedStyle(node).scale)||1;
   node.animate(from>to+.004?[{scale:from,easing:'ease-out'},{scale:to,offset:.22,easing:'cubic-bezier(.2,.8,.25,1)'},{scale:1}]:[{scale:from},{scale:1}],{id:'press',duration:260,easing:'cubic-bezier(.2,.8,.25,1)'});
   press.cancel();
  };
  const down=(event:PointerEvent)=>{
   release();
   if(event.button!==0||!(event.target instanceof Element)||matchMedia('(prefers-reduced-motion: reduce)').matches)return;
   const control=event.target.closest<HTMLElement>(pressable);
   if(!control||typeof control.animate!=='function'||control.matches(':disabled,[aria-disabled=true]')||control.closest('[inert]'))return;
   // Cards press their artwork; the text beside it stays readable and still.
   const node=control.querySelector<HTMLElement>('.card-artwork,.playlist-artwork-tone')??control;
   const to=pressScale(node.offsetWidth,node.offsetHeight);
   held={node,to,press:node.animate([{scale:1},{scale:to}],{id:'press',duration:90,easing:'cubic-bezier(.3,.6,.4,1)',fill:'forwards'})};
  };
  document.addEventListener('pointerdown',down,true);
  for(const name of ['pointerup','pointercancel','dragstart'])document.addEventListener(name,release,true);
  window.addEventListener('blur',release);
  return()=>{release();document.removeEventListener('pointerdown',down,true);for(const name of ['pointerup','pointercancel','dragstart'])document.removeEventListener(name,release,true);window.removeEventListener('blur',release);};
 },[]);
}
