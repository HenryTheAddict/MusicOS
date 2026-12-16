import {act,cleanup,render} from '@testing-library/react';
import {afterAll,afterEach,beforeEach,expect,it,vi} from 'vitest';
import BeatPulseGrid from '../src/BeatPulseGrid';
import MovingIcons from '../src/MovingIcons';
import * as svgMorph from '../src/svgMorph';
import type {Clock} from '../src/playbackFeed';

const playback=vi.hoisted(()=>({clock:{} as Clock,listeners:new Set<()=>void>()}));
vi.mock('../src/playbackFeed',()=>({
 currentPlaybackClock:()=>playback.clock,
 clockPosition:(clock:Clock)=>clock.position,
 subscribePlaybackClock:(listener:()=>void)=>{
  playback.listeners.add(listener);
  return ()=>playback.listeners.delete(listener);
 },
}));

const props={trackId:1,playing:true,active:true,reduced:false};
const frames=new Map<number,FrameRequestCallback>();
let nextFrame=0;
function tick(now:number){
 const next=[...frames.values()];
 frames.clear();
 act(()=>next.forEach(render=>render(now)));
}
function publish(clock:Partial<Clock>){
 act(()=>{
  Object.assign(playback.clock,clock);
  playback.listeners.forEach(listener=>listener());
 });
}

beforeEach(()=>{
 playback.clock={receivedAt:0,playing:true,speed:1,trackId:1,position:0,levels:[.8,.6,.4],reverbFrames:0};
 vi.stubGlobal('requestAnimationFrame',(callback:FrameRequestCallback)=>{
  frames.set(++nextFrame,callback);
  return nextFrame;
 });
 vi.stubGlobal('cancelAnimationFrame',(id:number)=>frames.delete(id));
});
afterEach(()=>{
 cleanup();
 frames.clear();
 vi.restoreAllMocks();
});
afterAll(()=>vi.unstubAllGlobals());

it.each([['Beat Pulse',BeatPulseGrid],['Moving Icons',MovingIcons]] as const)('%s owns one frame while playing and stops it for paused, reduced, hidden and mismatched playback',(_name,Scene)=>{
 const view=render(<Scene {...props}/>);
 expect(frames.size).toBe(1);
 tick(16);
 expect(frames.size).toBe(1);
 publish({playing:false});
 expect(frames.size).toBe(0);
 expect(view.container.querySelector('[data-settling]')).not.toBeNull();
 view.rerender(<Scene {...props} playing={false}/>);
 publish({playing:true});
 expect(frames.size).toBe(0);
 view.rerender(<Scene {...props} reduced/>);
 expect(frames.size).toBe(0);
 view.rerender(<Scene {...props}/>);
 expect(frames.size).toBe(1);
 const hidden=vi.spyOn(document,'hidden','get').mockReturnValue(true);
 act(()=>document.dispatchEvent(new Event('visibilitychange')));
 expect(frames.size).toBe(0);
 hidden.mockReturnValue(false);
 act(()=>document.dispatchEvent(new Event('visibilitychange')));
 expect(frames.size).toBe(1);
 publish({trackId:2});
 expect(frames.size).toBe(0);
 expect(view.container.querySelector('[data-settling]')).toBeNull();
});

it('pulses the Playlist cell as a unit and restores its resting transform for Reduced Motion',()=>{
 const view=render(<BeatPulseGrid {...props} playing={false}/>);
 const playlist=view.container.querySelector<HTMLElement>('[data-icon=Playlist][data-beat-selected=true]')!;
 const cell=playlist.parentElement!;
 const restingTransform=cell.style.transform;
 const geometry=playlist.innerHTML;
 view.rerender(<BeatPulseGrid {...props}/>);
 tick(16);
 expect(Number(cell.style.getPropertyValue('--beat-glow'))).toBeGreaterThan(0);
 expect(cell.style.transform).not.toBe(restingTransform);
 expect(playlist.innerHTML).toBe(geometry);
 view.rerender(<BeatPulseGrid {...props} reduced/>);
 expect(cell.style.getPropertyValue('--beat-glow')).toBe('0');
 expect(cell.style.transform).toBe(restingTransform);
 expect(playlist.innerHTML).toBe(geometry);
 expect(frames.size).toBe(0);
});

it('keeps a travelling sway with empty meters but does not bounce with absent or invalid BPM',()=>{
 publish({levels:[]});
 const view=render(<MovingIcons {...props}/>);
 const scene=view.container.querySelector<HTMLElement>('.moving-icons-scene')!;
 const cells=Array.from(scene.querySelectorAll<HTMLElement>('.moving-icons-cell'));
 tick(16);
 const sway=cells[0].style.getPropertyValue('--moving-sway');
 expect(sway).not.toBe(cells[1].style.getPropertyValue('--moving-sway'));
 expect(scene.style.getPropertyValue('--moving-beat')).toBe('0.000');
 tick(32);
 expect(cells[0].style.getPropertyValue('--moving-sway')).not.toBe(sway);
 view.rerender(<MovingIcons {...props} bpm={NaN}/>);
 tick(48);
 expect(scene.style.getPropertyValue('--moving-beat')).toBe('0.000');
 view.rerender(<MovingIcons {...props} bpm={120}/>);
 tick(64);
 expect(Number(scene.style.getPropertyValue('--moving-beat'))).toBeGreaterThan(0);
 view.rerender(<MovingIcons {...props} bpm={120} beatSync={false}/>);
 tick(80);
 expect(scene.style.getPropertyValue('--moving-beat')).toBe('0.000');
});

it('advances Moving Icons one glyph at a time and clears an in-flight morph for Reduced Motion',()=>{
 const renders:ReturnType<typeof vi.fn>[]=[];
 const prepare=vi.spyOn(svgMorph,'prepareSvgMorph').mockImplementation((host,_from,_to,duration)=>{
  host.dataset.morphing='true';
  host.innerHTML='<svg><path/></svg>';
  let start:number|undefined;
  const render=vi.fn((now:number)=>now-(start??=now)<duration);
  renders.push(render);
  return render;
 });
 const view=render(<MovingIcons {...props}/>);
 const cells=view.container.querySelectorAll<HTMLElement>('.moving-icons-cell');
 const morph=cells[0].querySelector('.moving-icons-morph')!;
 const [from,to]=cells[0].querySelectorAll('.moving-icons-glyph');
 tick(0);
 expect(prepare).not.toHaveBeenCalled();
 tick(480);
 expect(prepare).toHaveBeenCalledExactlyOnceWith(morph,from.innerHTML,to.innerHTML,320);
 expect(cells[0].hasAttribute('data-alternate')).toBe(true);
 expect(view.container.querySelectorAll('[data-morphing]')).toHaveLength(1);
 tick(600);
 expect(renders[0]).toHaveBeenLastCalledWith(600);
 expect(frames.size).toBe(1);
 tick(800);
 expect(morph.childElementCount).toBe(0);
 tick(960);
 expect(cells[1].hasAttribute('data-alternate')).toBe(true);
 expect(view.container.querySelectorAll('[data-morphing]')).toHaveLength(1);
 view.rerender(<MovingIcons {...props} reduced/>);
 expect(view.container.querySelector('[data-morphing],.moving-icons-morph svg')).toBeNull();
 expect(cells[1].hasAttribute('data-alternate')).toBe(true);
 expect(frames.size).toBe(0);
 tick(1440);
 expect(prepare).toHaveBeenCalledTimes(2);
});
