import { act, fireEvent, render, renderHook, screen, waitFor, cleanup } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import PlaybackProgress from "../src/PlaybackProgress";
import { smoothPath } from "../src/smoothCorners";
import { emptyPlayback } from "../src/bridge";
import { usePlaybackFeed } from "../src/playbackFeed";
import type { Track } from "../src/types";
afterEach(cleanup);
test("progress fill follows real time, clamps, and resets for a new track", () => {
  const seek=vi.fn().mockResolvedValue(undefined);
  const {container,rerender}=render(<PlaybackProgress trackId={1} position={50} duration={200} seek={seek}/>);
  expect(container.querySelector(".progress-rail > span")).toHaveStyle({transform:"scaleX(0.25)"});
  expect(screen.getByRole("slider")).toHaveAttribute("aria-valuetext","0:50 of 3:20");
  rerender(<PlaybackProgress trackId={2} position={300} duration={100} seek={seek}/>);
  expect(container.querySelector(".progress-rail > span")).toHaveStyle({transform:"scaleX(1)"});
});
test('live progress glides at source speed, clamps, and stops on pause or Reduced Motion',()=>{
 const callbacks=new Map<number,FrameRequestCallback>();
 let nextId=0,now=1000;
 vi.spyOn(window,'requestAnimationFrame').mockImplementation(callback=>{callbacks.set(++nextId,callback);return nextId;});
 vi.spyOn(window,'cancelAnimationFrame').mockImplementation(id=>{callbacks.delete(id);});
 vi.spyOn(performance,'now').mockImplementation(()=>now);
 const media=Object.assign(new EventTarget(),{media:'(prefers-reduced-motion: reduce)',matches:false,onchange:null,addListener(){},removeListener(){}});
 vi.spyOn(window,'matchMedia').mockReturnValue(media);
 const frame=(at:number)=>act(()=>{now=at;const pending=[...callbacks.values()];callbacks.clear();pending.forEach(fn=>fn(at));});
 try{
  const feed=renderHook(()=>usePlaybackFeed(emptyPlayback));const update=feed.result.current[1];
  act(()=>update({track:{id:909} as Track,is_playing:true,position:9.5,listening:{speed:2} as never}));
  const seek=vi.fn(),props={trackId:909,position:0,duration:10,seek};
  const progress=render(<PlaybackProgress {...props}/>);
  const fill=()=>progress.container.querySelector('.progress-rail > span');
  const slider=screen.getByRole('slider');
  frame(1100);expect(fill()).toHaveStyle({transform:'scaleX(0.97)'});
  frame(1300);expect(fill()).toHaveStyle({transform:'scaleX(1)'});expect(callbacks.size).toBe(0);
  act(()=>update({position:4,is_playing:false}));expect(slider).toHaveValue('4');expect(callbacks.size).toBe(0);
  act(()=>update({is_playing:true}));frame(1400);expect(slider).toHaveValue('4.2');
  act(()=>update({position:1},true));expect(slider).toHaveValue('1');
  act(()=>{media.matches=true;media.dispatchEvent(new Event('change'));});expect(callbacks.size).toBe(0);
  act(()=>update({position:2}));frame(1500);expect(slider).toHaveValue('2');
  act(()=>{media.matches=false;media.dispatchEvent(new Event('change'));});expect(callbacks.size).toBe(1);
  progress.rerender(<PlaybackProgress {...props} trackId={910} position={0.5}/>);
  expect(slider).toHaveValue('0.5');expect(callbacks.size).toBe(0);
  act(()=>update(emptyPlayback));
 }finally{cleanup();vi.restoreAllMocks();}
});
test('pointer scrubbing uses frozen geometry even when hover changes the visible rail',async()=>{
 const seek=vi.fn().mockResolvedValue(undefined);render(<PlaybackProgress revealTime trackId={55} live={false} position={20} duration={200} seek={seek}/>);
 const slider=screen.getByRole('slider');const rect=vi.spyOn(slider,'getBoundingClientRect').mockReturnValue({left:10,width:200} as DOMRect);
 const pointer=(type:string,x:number)=>{const event=new MouseEvent(type,{bubbles:true,clientX:x,button:0});Object.defineProperty(event,'pointerId',{value:1});fireEvent(slider,event);};
 pointer('pointerdown',60);expect(slider).toHaveValue('50');
 rect.mockReturnValue({left:10,width:100} as DOMRect);pointer('pointermove',110);expect(slider).toHaveValue('100');
 pointer('pointerup',110);await waitFor(()=>expect(seek).toHaveBeenCalledExactlyOnceWith(100));
});
test('pointer cancellation restores acknowledged progress without seeking',()=>{
 const seek=vi.fn();render(<PlaybackProgress trackId={55} live={false} position={20} duration={200} seek={seek}/>);
 const slider=screen.getByRole('slider');fireEvent.pointerDown(slider);fireEvent.change(slider,{target:{value:'100'}});fireEvent.pointerCancel(slider);
 expect(slider).toHaveValue('20');expect(seek).not.toHaveBeenCalled();
});
test("scrubbing stays steady during playback events and commits once on release", async () => {
  const seek=vi.fn().mockResolvedValue(undefined);
  const {rerender}=render(<PlaybackProgress trackId={1} position={10} duration={200} seek={seek}/>);
  const slider=screen.getByRole("slider");
  fireEvent.pointerDown(slider);fireEvent.change(slider,{target:{value:"120"}});
  rerender(<PlaybackProgress trackId={1} position={11} duration={200} seek={seek}/>);
  expect(slider).toHaveValue("120");expect(seek).not.toHaveBeenCalled();
  fireEvent.pointerUp(slider);await waitFor(()=>expect(seek).toHaveBeenCalledExactlyOnceWith(120));
});
test("seek failures are visible and empty playback is disabled", async () => {
  const seek=vi.fn().mockRejectedValue(new Error("decoder"));
  const {rerender}=render(<PlaybackProgress trackId={1} position={10} duration={200} seek={seek}/>);
  fireEvent.change(screen.getByRole("slider"),{target:{value:"20"}});
  await waitFor(()=>expect(screen.getByRole("alert")).toHaveTextContent("Could not seek"));
  rerender(<PlaybackProgress position={0} duration={0} seek={seek}/>);
  expect(screen.getByRole("slider")).toBeDisabled();
});
test("100% smooth artwork matches Sketch exported control points and scales its radius", () => {
  const path=smoothPath(128,128,16,1);
  expect(path).toContain("15.0849");expect(path).toContain("22.6274");expect(path).toContain("27.3137");expect(path).toContain("4.6863");
  expect(smoothPath(256,256,32,1)).toContain("30.1699");
  expect(smoothPath(128,128,16,.6)).not.toEqual(path);
});
test('the rail marks planned and active mixes for the exact queue entry without adding a hit target',async()=>{
 const seek=vi.fn().mockResolvedValue(undefined);
 const plannedMix={outgoing_entry:1,incoming_entry:2,kind:'beat_match' as const,outgoing_cue:170,seconds:10};
 const transition={outgoing_entry:1,incoming_entry:2,status:'scheduled' as const,active:false,
  outgoing_cue:172,incoming_cue:1,seconds:8,source_seconds:8,tempo:1.05};
 const props={trackId:1,entryId:1,djMode:true,position:60,duration:180,seek,live:false,plannedMix};
 const {container,rerender}=render(<PlaybackProgress {...props}/>);
 const band=()=>container.querySelector('.transition-region');
 const slider=()=>screen.getByRole('slider');
 expect(container.querySelector('output')).toHaveTextContent('1:00 / 3:00');
 expect(band()).toHaveAttribute('data-state','planned');
 expect(slider()).toHaveAccessibleDescription('AutoMix planned, 2:50 to 3:00');
 expect(screen.queryByRole('button')).not.toBeInTheDocument();
 fireEvent.change(slider(),{target:{value:'174'}});
 await waitFor(()=>expect(seek).toHaveBeenCalledExactlyOnceWith(174));

 rerender(<PlaybackProgress {...props} transition={transition} showTime={false}/>);
 expect(container.querySelector('output')).toBeNull();
 expect(band()).toHaveAttribute('data-state','scheduled');
 expect(slider()).toHaveAccessibleDescription('AutoMix scheduled, 2:52 to 3:00');

 rerender(<PlaybackProgress {...props} entryId={2} duration={220} transition={{...transition,active:true}}/>);
 expect(band()).toHaveAttribute('data-state','active');
 expect(slider()).toHaveAccessibleDescription('AutoMix active, 0:01 to 0:09');

 rerender(<PlaybackProgress {...props} entryId={3} transition={transition}/>);
 expect(band()).toBeNull();
 rerender(<PlaybackProgress {...props} djMode={false} transition={transition}/>);
 expect(band()).toBeNull();
});
