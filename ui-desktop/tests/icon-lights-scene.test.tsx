import {cleanup,render} from '@testing-library/react';
import {afterEach,expect,it,vi} from 'vitest';
import type {IconLight} from '../src/iconLights';
const seen=vi.hoisted(()=>({calls:[] as {icons:IconLight[];settle:boolean}[]}));
vi.mock('../src/iconLights',()=>({useIconLights:()=>(icons:IconLight[],_now:number,settle:boolean)=>{seen.calls.push({icons,settle});}}));
vi.mock('../src/AssetIcon',()=>({AssetIcon:({name,className=''}:{name:string;className?:string})=><i className={`asset-icon ${className}`} data-icon={name}><svg/></i>}));
vi.mock('../src/svgMorph',()=>({prepareSvgMorph:()=>undefined}));
const feed=vi.hoisted(()=>({clock:{trackId:1,playing:true,position:2,speed:1,levels:[.8,.6,.5]},position:vi.fn(()=>8),change:()=>{}}));
vi.mock('../src/playbackFeed',()=>({currentPlaybackClock:()=>feed.clock,clockPosition:feed.position,subscribePlaybackClock:(change:()=>void)=>{feed.change=change;return()=>{};}}));
import BeatPulseGrid from '../src/BeatPulseGrid';
import MovingIcons from '../src/MovingIcons';
afterEach(()=>{cleanup();seen.calls=[];vi.unstubAllGlobals();});
it.each([['Beat Pulse',BeatPulseGrid],['Moving Icons',MovingIcons]])('%s hands every icon to the HDR canvas with usable values, playing and paused',(_name,Scene)=>{
 vi.stubGlobal('ResizeObserver',class{observe(){}disconnect(){}});
 const frames:FrameRequestCallback[]=[];vi.stubGlobal('requestAnimationFrame',(run:FrameRequestCallback)=>frames.push(run));vi.stubGlobal('cancelAnimationFrame',()=>{});
 feed.clock.playing=true;
 render(<Scene hdr playing active reduced={false} trackId={1} bpm={120}/>);
 for(let i=0;i<40;i++){feed.position.mockReturnValue(8+i/20);frames.at(-1)!(90000+i*50);}
 const playing=seen.calls.at(-1)!;expect(playing.settle).toBe(false);
 feed.clock.playing=false;feed.change();
 const paused=seen.calls.at(-1)!;expect(paused.settle).toBe(true);
 for(const {icons} of [playing,paused]){
  expect(icons.length).toBeGreaterThan(8);
  for(const icon of icons){
   for(const value of [icon.x,icon.y,icon.scale,icon.angle,icon.stretch,icon.opacity,icon.glow])expect(Number.isFinite(value)).toBe(true);
   expect(icon.opacity).toBeGreaterThan(0);expect(icon.opacity).toBeLessThanOrEqual(1);
  }
 }
 expect(paused.icons.every(icon=>icon.from===undefined&&icon.glow<=.01)).toBe(true);
 expect(Math.max(...playing.icons.map(icon=>icon.glow))).toBeGreaterThan(.3);
});
