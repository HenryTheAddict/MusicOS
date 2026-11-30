import {act,cleanup,renderHook} from '@testing-library/react';
import {afterEach,expect,it,vi} from 'vitest';
import {useLyricFollow} from '../src/useLyricFollow';
import type {LyricDocument} from '../src/lyrics';
afterEach(()=>{cleanup();vi.unstubAllGlobals();document.body.replaceChildren();});
it('moves continuously between mounted cues, reverses from the displayed offset and stops after completion',()=>{
 const host=document.createElement('div');document.body.append(host);
 Object.defineProperties(host,{clientHeight:{value:200},scrollHeight:{value:1200}});
 host.getBoundingClientRect=()=>({top:0} as DOMRect);
 for(let i=0;i<3;i++){const line=document.createElement('button');line.dataset.line=String(i);line.getBoundingClientRect=()=>({top:100+i*150-host.scrollTop,bottom:140+i*150-host.scrollTop} as DOMRect);host.append(line);}
 let serial=0;const frames=new Map<number,FrameRequestCallback>();
 vi.stubGlobal('requestAnimationFrame',(cb:FrameRequestCallback)=>{frames.set(++serial,cb);return serial;});vi.stubGlobal('cancelAnimationFrame',(id:number)=>frames.delete(id));
 const ref={current:host},doc={} as LyricDocument;
 const {rerender,unmount}=renderHook(({focus,following})=>useLyricFollow(ref,{active:true,following,doc,trackId:1,variant:'visualizer',focus,last:focus,layoutEpoch:0}),{initialProps:{focus:0,following:true}});
 expect(frames.size).toBe(0);const initial=host.scrollTop;
 const run=(at:number)=>{const jobs=[...frames.values()];frames.clear();act(()=>jobs.forEach(job=>job(at)));};
 rerender({focus:1,following:true});const began=performance.now();run(began+100);expect(host.scrollTop).toBeGreaterThan(initial);const midway=host.scrollTop;
 rerender({focus:0,following:true});expect(host.scrollTop).toBe(midway);run(performance.now()+240);expect(host.scrollTop).toBeCloseTo(initial);expect(frames.size).toBe(0);
 rerender({focus:2,following:true});expect(frames.size).toBe(1);rerender({focus:2,following:false});expect(frames.size).toBe(0);unmount();expect(frames.size).toBe(0);
});

it.each([false,true])('returns to the full-view reading anchor with reduced motion %s',reduced=>{
 const host=document.createElement('div'),line=document.createElement('button');
 document.body.append(host);host.append(line);
 line.dataset.line='0';
 Object.defineProperties(host,{clientHeight:{value:200},scrollHeight:{value:1000}});
 host.getBoundingClientRect=()=>({top:0} as DOMRect);
 line.getBoundingClientRect=()=>({top:250-host.scrollTop,bottom:290-host.scrollTop} as DOMRect);
 const frames=new Map<number,FrameRequestCallback>();let serial=0;
 vi.stubGlobal('requestAnimationFrame',(cb:FrameRequestCallback)=>{frames.set(++serial,cb);return serial;});
 vi.stubGlobal('cancelAnimationFrame',(id:number)=>frames.delete(id));
 vi.stubGlobal('matchMedia',()=>({matches:reduced,addEventListener:vi.fn(),removeEventListener:vi.fn()}));
 const doc={} as LyricDocument,ref={current:host};
 const {rerender}=renderHook(following=>useLyricFollow(ref,{active:true,following,doc,trackId:1,variant:'full',focus:0,last:0,layoutEpoch:0}),{initialProps:true});
 expect(host.scrollTop).toBe(198);
 rerender(false);host.scrollTop=400;
 rerender(true);
 if(reduced){
  expect(host.scrollTop).toBe(198);
  expect(frames.size).toBe(0);
 }else{
  expect(host.scrollTop).toBe(400);
  const run=(at:number)=>{const jobs=[...frames.values()];frames.clear();act(()=>jobs.forEach(job=>job(at)));};
  const began=performance.now();run(began+90);
  expect(host.scrollTop).toBeGreaterThan(198);
  expect(host.scrollTop).toBeLessThan(400);
  run(began+200);expect(host.scrollTop).toBe(198);expect(frames.size).toBe(0);
 }
});
