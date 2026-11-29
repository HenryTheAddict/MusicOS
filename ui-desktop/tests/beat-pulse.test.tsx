import {afterEach,describe,expect,it,vi} from 'vitest';
import {cleanup,render,within} from '@testing-library/react';
import BeatPulseGrid,{beatPosition,downbeatGlyph,gridSize,rippleGlow,ripplePulse} from '../src/BeatPulseGrid';
vi.mock('../src/AssetIcon',()=>({AssetIcon:({name}:{name:string})=><i className="asset-icon" data-icon={name}><svg /></i>}));
vi.mock('../src/svgMorph',()=>({prepareSvgMorph:(host:HTMLElement)=>{
 host.dataset.morphing='true';
 return ()=>true;
}}));
const feed=vi.hoisted(()=>({clock:{trackId:1,playing:true,position:2,speed:1,levels:[] as number[]},position:vi.fn(()=>2)}));
vi.mock('../src/playbackFeed',()=>({currentPlaybackClock:()=>feed.clock,clockPosition:feed.position,subscribePlaybackClock:()=>()=>{}}));
afterEach(()=>{cleanup();vi.unstubAllGlobals();});
describe('beat pulse math',()=>{
 it('uses the heart phase and offset and follows seeks',()=>{expect(beatPosition(2,120,.5)).toBeCloseTo(3.1);expect(beatPosition(0,120)).toBeCloseTo(.1);});
 it('does not invent beats for missing or invalid tempo',()=>{for(const bpm of [undefined,0,NaN,Infinity,401])expect(beatPosition(2,bpm)).toBeNull();expect(beatPosition(NaN,120)).toBeNull();expect(ripplePulse(null,0)).toBe(0);});
 it('delays the pulse by distance from center',()=>{expect(ripplePulse(0,0)).toBe(1);expect(ripplePulse(.32,2)).toBeCloseTo(1);expect(ripplePulse(0,2)).toBe(0);});
 it.each([20,120,400])('eases into the beat at %i BPM without a glow jump at 60 fps',bpm=>{
  const beatsPerSecond=bpm/60,attack=.08*beatsPerSecond;
  const glow=(time:number)=>rippleGlow(time*beatsPerSecond,0,1,attack);
  expect(glow(-.081)).toBeLessThan(.27);
  expect(glow(-.04)).toBeGreaterThan(glow(-.07));
  expect(glow(-.01)).toBeGreaterThan(glow(-.04));
  expect(glow(0)).toBeCloseTo(.56);
  expect(glow(.01)).toBeLessThan(glow(0));
  for(let time=-.08;time<.06;time+=.001){
   expect(Math.abs(glow(time+1/60)-glow(time))).toBeLessThan(.105);
  }
  expect(rippleGlow(null,0,.6,attack)).toBe(.6);
 });
 it('swaps only a few glyphs on fourth beats and cycles',()=>{expect(downbeatGlyph(3.99,0)).toBe(0);expect(downbeatGlyph(4,0)).toBe(1);expect(downbeatGlyph(4,1)).toBe(0);expect(downbeatGlyph(32,0)).toBe(2);expect(downbeatGlyph(60,0)).toBe(0);expect(downbeatGlyph(null,0)).toBe(0);});
 it('balances counts within the chrome-free wide and compact areas',()=>{expect(gridSize(440,264)).toEqual({columns:4,rows:2});expect(gridSize(1240,584)).toEqual({columns:11,rows:5});expect(gridSize(0,0)).toEqual({columns:1,rows:1});});
 it('leaves room for maximum pulse translation, scale and rotation',()=>{const extent=48*1.32*(Math.cos(8*Math.PI/180)+Math.sin(8*Math.PI/180))+24;for(const [width,height] of [[440,264],[1240,584]]){const {columns,rows}=gridSize(width,height);expect(width/columns).toBeGreaterThan(extent);expect(height/rows).toBeGreaterThan(extent);}});
});
describe('motion lifecycle',()=>{
 function setup(){vi.stubGlobal('ResizeObserver',class{observe(){}disconnect(){}});const request=vi.fn<(callback:FrameRequestCallback)=>number>(()=>1),cancel=vi.fn();vi.stubGlobal('requestAnimationFrame',request);vi.stubGlobal('cancelAnimationFrame',cancel);return {request,cancel};}
 it('bounds visible glow steps when the meters rise during a beat attack',()=>{
  const {request}=setup();
  const view=render(<BeatPulseGrid playing active reduced={false} trackId={1} bpm={120}/>);
  const center=view.container.querySelectorAll<HTMLElement>('.beat-pulse-cell')[4];
  const samples=Array.from({length:28},(_,i)=>{
   const time=(i-20)/60;
   feed.position.mockReturnValue(2+time);
   feed.clock.levels=time<-.05?[.4,.35,.25]:[.76,.5,.35];
   request.mock.calls.at(-1)![0](i*1000/60);
   return {time,glow:Number(center.style.getPropertyValue('--beat-glow'))};
  });
  expect(Math.max(...samples.slice(1).map((sample,i)=>Math.abs(sample.glow-samples[i].glow)))).toBeLessThan(.105);
  const peak=samples.reduce((a,b)=>a.glow>b.glow?a:b);
  expect(Math.abs(peak.time)).toBeLessThanOrEqual(.08);
  expect(peak.glow).toBeGreaterThan(samples[15].glow);
  feed.position.mockReturnValue(2);
  feed.clock.levels=[];
 });
 it('switches from BPM and downbeat glyphs to levels only when Beat Sync is off',()=>{
  const {request}=setup();feed.clock.levels=[.9];feed.position.mockClear();
  const view=render(<BeatPulseGrid playing active reduced={false} trackId={1} bpm={120}/>);
  request.mock.calls.at(-1)![0](0);expect(feed.position).toHaveBeenCalled();
  const cell=view.container.querySelector('.beat-pulse-cell') as HTMLElement;
  expect((cell.children[1] as HTMLElement).style.opacity).toBe('1');
  view.rerender(<BeatPulseGrid beatSync={false} playing active reduced={false} trackId={1} bpm={120}/>);feed.position.mockClear();
  request.mock.calls.at(-1)![0](1);const high=cell.style.transform;
  expect((cell.children[0] as HTMLElement).style.opacity).toBe('1');expect((cell.children[1] as HTMLElement).style.opacity).toBe('0');
  feed.clock.levels=[.45];request.mock.calls.at(-1)![0](2);expect(cell.style.transform).not.toBe(high);
  feed.clock.levels=[];request.mock.calls.at(-1)![0](3);expect(cell.style.transform).not.toContain('NaN');expect(feed.position).not.toHaveBeenCalled();
 });
 it('renders a static decorative grid with no rAF in Reduced Motion',()=>{const {request}=setup();const view=render(<BeatPulseGrid playing active reduced trackId={1} bpm={120}/>);expect(within(view.container).queryAllByRole('button')).toHaveLength(0);expect(view.container.querySelector('[aria-hidden=true]')).not.toBeNull();expect(new Set(Array.from(view.container.querySelectorAll('[data-icon]'),icon=>icon.getAttribute('data-icon'))).size).toBe(7);expect(request).not.toHaveBeenCalled();});
 it('cancels its sole frame on pause and unmount',()=>{const {request,cancel}=setup();const view=render(<BeatPulseGrid playing active reduced={false} trackId={1} bpm={120}/>);expect(request).toHaveBeenCalledTimes(1);view.rerender(<BeatPulseGrid playing={false} active reduced={false} trackId={1} bpm={120}/>);expect(cancel).toHaveBeenCalledWith(1);expect(request).toHaveBeenCalledTimes(1);view.unmount();});
 it('reveals each morph target on pause and holds the same glyphs on resume',()=>{
  const {request}=setup();
  feed.position.mockReturnValue(1);
  const props={active:true,reduced:false,trackId:1,bpm:120};
  const view=render(<BeatPulseGrid {...props} playing/>);
  const glyphs=()=>Array.from(view.container.querySelectorAll('[data-beat-selected]'));
  const tick=(now:number)=>request.mock.calls.at(-1)![0](now);
  tick(16);
  feed.position.mockReturnValue(2);
  tick(32);
  const selected=glyphs();
  expect(view.container.querySelector('[data-morphing=true]')).not.toBeNull();
  expect(selected[0]).toHaveAttribute('data-icon','hearted');
  view.rerender(<BeatPulseGrid {...props} playing={false}/>);
  expect(view.container.querySelector('[data-morphing=true]')).toBeNull();
  expect(glyphs()).toEqual(selected);
  feed.position.mockReturnValue(1.94);
  view.rerender(<BeatPulseGrid {...props} playing/>);
  tick(48);
  expect(glyphs()).toEqual(selected);
  expect(view.container.querySelector('[data-morphing=true]')).toBeNull();
  feed.position.mockReturnValue(4);
  tick(64);
  expect(glyphs()).not.toEqual(selected);
  feed.position.mockReturnValue(2);
 });
 it('does not schedule frames for inactive or hidden views',()=>{const {request}=setup();const view=render(<BeatPulseGrid playing active={false} reduced={false} trackId={1} bpm={120}/>);expect(request).not.toHaveBeenCalled();view.unmount();vi.spyOn(document,'hidden','get').mockReturnValue(true);render(<BeatPulseGrid playing active reduced={false} trackId={1} bpm={120}/>);expect(request).not.toHaveBeenCalled();vi.restoreAllMocks();});
});
