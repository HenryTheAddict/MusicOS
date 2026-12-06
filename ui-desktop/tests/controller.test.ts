import {afterEach,beforeEach,expect,test,vi} from 'vitest';
const state=vi.hoisted(()=>({input:undefined as undefined|((v:any)=>void),listeners:new Set<()=>void>(),clock:{receivedAt:10000,playing:false,speed:1,trackId:1,position:.48,levels:[],reverbFrames:0}}));
vi.mock('../src/bridge',()=>({native:true,call:vi.fn(()=>Promise.resolve({})),subscribe:vi.fn((_name:string,fn:(v:any)=>void)=>{state.input=fn;return Promise.resolve(()=>{state.input=undefined;});})}));
vi.mock('../src/playbackFeed',()=>({currentPlaybackClock:()=>state.clock,clockPosition:()=>state.clock.position,subscribePlaybackClock:(fn:()=>void)=>{state.listeners.add(fn);return()=>state.listeners.delete(fn);}}));
vi.mock('../src/heartVisibility',()=>({beatOffsets:new Map()}));
import {call} from '../src/bridge';
import {axisDirection,controllerBack,controllerScope,defaultController,focusDirection,installController,navigationScore,type ControllerActions} from '../src/controller';
const actions=()=>Object.fromEntries(['play','previous','next','panel','visualizer','favorite','seek','back','error'].map(k=>[k,vi.fn()])) as unknown as ControllerActions;
let cleanup=()=>{};
function shown(el:HTMLElement,x=0,y=0){const r={x,y,left:x,top:y,width:44,height:44,right:x+44,bottom:y+44,toJSON:()=>({})};el.getBoundingClientRect=()=>r;el.getClientRects=()=>[r] as unknown as DOMRectList;return el;}
const press=(control:string,value=1)=>state.input?.({device:1,control,value});
beforeEach(()=>{vi.useFakeTimers();vi.mocked(call).mockClear();vi.spyOn(document,'hasFocus').mockReturnValue(true);vi.spyOn(document,'hidden','get').mockReturnValue(false);vi.spyOn(performance,'now').mockReturnValue(10000);state.clock.playing=false;document.body.innerHTML='<div class="app-shell"></div>';shown(document.querySelector<HTMLElement>('.app-shell')!);});
afterEach(()=>{cleanup();cleanup=()=>{};document.body.innerHTML='';vi.restoreAllMocks();vi.useRealTimers();});
test('stick hysteresis and spatial navigation avoid diagonal drift',()=>{expect(axisDirection(.4,0)).toBe(0);expect(axisDirection(.6,0)).toBe(1);expect(axisDirection(.4,1)).toBe(1);expect(axisDirection(.3,1)).toBe(0);expect(axisDirection(-.4,1)).toBe(0);expect(axisDirection(NaN,1)).toBe(0);expect(navigationScore({x:0,y:0},{x:-20,y:0},'right')).toBe(Infinity);expect(navigationScore({x:0,y:0},{x:20,y:0},'right')).toBeLessThan(navigationScore({x:0,y:0},{x:10,y:50},'right'));});
test('focus stays inside active dialogs and Back cancels the dialog before navigation',()=>{const shell=document.querySelector('.app-shell')!;shell.innerHTML='<button id="outside">Outside</button><dialog open><button id="a">One</button><button id="b">Two</button></dialog>';for(const [i,e] of Array.from(shell.querySelectorAll<HTMLElement>('*')).entries())shown(e,i*60,0);const a=document.querySelector<HTMLButtonElement>('#a')!,b=document.querySelector<HTMLButtonElement>('#b')!,dialog=document.querySelector('dialog')!;a.focus();expect(focusDirection('right')).toBe(true);expect(document.activeElement).toBe(b);const back=vi.fn(),cancel=vi.fn((e:Event)=>e.preventDefault());dialog.addEventListener('cancel',cancel);controllerBack(back);expect(cancel).toHaveBeenCalledOnce();expect(back).not.toHaveBeenCalled();});
test('scope checks only as many menus as needed to find the last visible one',()=>{
 const shell=document.querySelector('.app-shell')!;
 const menus=Array.from({length:6},()=>{const menu=shown(document.createElement('div'));menu.setAttribute('role','menu');shell.append(menu);return menu;});
 menus[5].style.opacity='0';
 const geometry=menus.map(menu=>vi.spyOn(menu,'getClientRects'));
 expect(controllerScope()).toBe(menus[4]);
 expect(geometry.map(read=>read.mock.calls.length)).toEqual([0,0,0,0,1,1]);
});
test('scroll fallback picks the first tallest visible scroll pane and skips shorter candidates',async()=>{
 const shell=document.querySelector('.app-shell')!;
 const makePane=(height:number)=>{const pane=shown(document.createElement('div'));Object.defineProperties(pane,{clientHeight:{value:height},scrollHeight:{value:height+20}});pane.style.overflowY='auto';pane.scrollBy=vi.fn();shell.append(pane);return pane;};
 const first=makePane(200),second=makePane(200),shorter=makePane(100),hidden=makePane(300);
 hidden.style.visibility='hidden';
 const secondGeometry=vi.spyOn(second,'getClientRects'),shorterGeometry=vi.spyOn(shorter,'getClientRects');
 cleanup=installController(defaultController,actions());await Promise.resolve();press('scroll_y',.5);
 expect(first.scrollBy).toHaveBeenCalledWith({top:-24,left:0,behavior:'instant'});
 expect(secondGeometry).not.toHaveBeenCalled();expect(shorterGeometry).not.toHaveBeenCalled();
 expect(hidden.scrollBy).not.toHaveBeenCalled();
});
test('a held transport button issues one command; release permits another and blur cancels repeat',async()=>{const a=actions();cleanup=installController(defaultController,a);await Promise.resolve();press('next');press('next');vi.advanceTimersByTime(1000);expect(a.next).toHaveBeenCalledOnce();press('next',0);press('next');expect(a.next).toHaveBeenCalledTimes(2);press('right');expect(vi.getTimerCount()).toBeGreaterThan(0);vi.mocked(document.hasFocus).mockReturnValue(false);window.dispatchEvent(new Event('blur'));expect(vi.getTimerCount()).toBe(0);press('play');expect(a.play).not.toHaveBeenCalled();});
test('activation clicks once; trigger seeks and axis release stops navigation timers',async()=>{const button=shown(document.createElement('button'));document.querySelector('.app-shell')!.append(button);button.focus();vi.runOnlyPendingTimers();const click=vi.fn();button.onclick=click;const a=actions();cleanup=installController(defaultController,a);await Promise.resolve();press('accept');press('accept');expect(click).toHaveBeenCalledOnce();press('seek_forward');expect(a.seek).toHaveBeenCalledWith(10);press('focus_x',.8);press('focus_x',0);expect(vi.getTimerCount()).toBe(0);});
test('focused heart uses acknowledged BPM phase and stops immediately on pause',async()=>{state.clock.playing=true;const heart=shown(document.createElement('button'));heart.className='track-favorite';Object.assign(heart.dataset,{bpm:'120',pulsing:'true',heartTrack:'1'});document.querySelector('.app-shell')!.append(heart);heart.focus();vi.runOnlyPendingTimers();cleanup=installController(defaultController,actions());await Promise.resolve();expect(vi.getTimerCount()).toBe(0);press('play');vi.advanceTimersByTime(20);expect(vi.mocked(call).mock.calls.some(([name,arg])=>name==='controller'&&(arg as any).request.kind==='beat')).toBe(true);state.clock.playing=false;state.listeners.forEach(fn=>fn());expect(vi.getTimerCount()).toBe(0);expect(call).toHaveBeenLastCalledWith('controller',{request:{action:'feedback',kind:'stop',key:'focus-ended'}});cleanup();cleanup=()=>{};expect(state.listeners.size).toBe(0);expect(vi.getTimerCount()).toBe(0);});
test('disabled feedback does not send rumble; reconnect/reset clears held buttons',async()=>{const a=actions();cleanup=installController({...defaultController,vibration:false},a);await Promise.resolve();press('play');press('reset',0);press('play');expect(a.play).toHaveBeenCalledTimes(2);expect(vi.mocked(call).mock.calls.some(([,arg])=>(arg as any).request.action==='feedback')).toBe(false);});
