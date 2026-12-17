import {useLayoutEffect,useRef,type CSSProperties,type ReactNode} from 'react';
import {AssetIcon} from './AssetIcon';
import {beatPosition,ripplePulse} from './BeatPulseGrid';
import {iconBackdropMotion} from './iconBackdropMotion';
import {clockPosition,currentPlaybackClock,subscribePlaybackClock} from './playbackFeed';
import {prepareSvgMorph} from './svgMorph';

const icons=[
 ['Album','Song','Playlist','Lossless','Sparklist'],
 ['hearted','SmartPlaylist','Album','Song','Playlist'],
 ['Song','Sparklist','Lossless','hearted','SmartPlaylist'],
];
const bands=[0,1,1,2,2];
const morphDuration=320;
const morphInterval=480;

type MovingIconsProps={
 beatSync?:boolean;
 bpm?:number;
 offset?:number;
 trackId?:number;
 playing:boolean;
 active:boolean;
 reduced:boolean;
 highlight?:ReactNode;
};

export default function MovingIcons({beatSync=true,bpm,offset,trackId,playing,active,reduced,highlight}:MovingIconsProps){
 const host=useRef<HTMLDivElement>(null);
 const nextCell=useRef(0);
 useLayoutEffect(()=>{
  const scene=host.current;
  if(!scene)return;
  const backdrop=iconBackdropMotion(scene);
  const cells=Array.from(scene.querySelectorAll<HTMLElement>('.moving-icons-cell'),(node,index)=>{
   const column=index%bands.length,row=Math.floor(index/bands.length);
   const glyphs=node.querySelectorAll<HTMLElement>('.moving-icons-glyph');
   const morph=node.querySelector<HTMLElement>('.moving-icons-morph')!;
   return {node,glyphs,morph,band:bands[column],phase:column*.72+row*.46};
  });
  const envelope=[0,0,0];
  let frame:number|undefined,previous:number|undefined;
  let nextMorph:number|undefined;
  let transition:{host:HTMLElement;render:(now:number)=>boolean}|undefined;
  let resting=false;
  function clearMorph(){
   if(!transition)return;
   delete transition.host.dataset.morphing;
   transition.host.replaceChildren();
   transition=undefined;
  }
  function stop(){
   if(frame!==undefined)cancelAnimationFrame(frame);
   frame=previous=nextMorph=undefined;
   clearMorph();
  }
  function paintGlyphs(now:number){
   if(transition&&!transition.render(now))clearMorph();
   nextMorph??=now+morphInterval;
   if(transition||now<nextMorph)return;
   nextMorph=now+morphInterval;
   const {node,glyphs,morph}=cells[nextCell.current];
   nextCell.current=(nextCell.current+1)%cells.length;
   const alternate=node.hasAttribute('data-alternate');
   const from=glyphs[alternate?1:0],to=glyphs[alternate?0:1];
   const render=prepareSvgMorph(morph,from.innerHTML,to.innerHTML,morphDuration);
   node.toggleAttribute('data-alternate',!alternate);
   if(render){
    transition={host:morph,render};
    render(now);
   }else{
    morph.replaceChildren();
   }
  }
  function paint(now:number){
   const clock=currentPlaybackClock();
   const elapsed=previous===undefined?16:Math.max(0,Math.min(64,now-previous));
   previous=now;
   const beat=beatSync?beatPosition(clockPosition(clock,now),bpm,offset):null;
   const pulse=ripplePulse(beat,0);
   scene!.style.setProperty('--moving-beat',pulse.toFixed(3));
   for(let band=0;band<3;band++){
    const level=clock.levels[band]??0;
    const target=Number.isFinite(level)?Math.sqrt(Math.min(1,Math.max(0,level))):0;
    const delta=target-envelope[band];
    envelope[band]+=delta*(1-Math.exp(-elapsed/(delta>0?35:130)));
    scene!.style.setProperty(`--moving-level-${band}`,envelope[band].toFixed(3));
   }
   const energy=(envelope[0]**2+envelope[1]**2+envelope[2]**2)/3;
   backdrop(energy,pulse,elapsed);
   const time=now*.0022;
   for(const {node,band,phase} of cells){
    const amplitude=2+envelope[band]*10;
    node.style.setProperty('--moving-sway',`${(Math.sin(time-phase)*amplitude*.72).toFixed(2)}px`);
    node.style.setProperty('--moving-bob',`${(Math.cos(time-phase)*amplitude).toFixed(2)}px`);
   }
   paintGlyphs(now);
   frame=requestAnimationFrame(paint);
  }
  function sync(){
   const clock=currentPlaybackClock();
   const available=active&&!reduced&&!document.hidden&&trackId!==undefined&&clock.trackId===trackId;
   if(available&&playing&&clock.playing){
    resting=false;
    scene!.removeAttribute('data-settling');
    if(frame===undefined)frame=requestAnimationFrame(paint);
   }else{
    scene!.toggleAttribute('data-settling',available);
    if(resting)return;
    resting=true;
    stop();
    envelope.fill(0);
    backdrop(0,0,0);
    scene!.style.removeProperty('--moving-beat');
    for(let band=0;band<3;band++)scene!.style.removeProperty(`--moving-level-${band}`);
    for(const {node} of cells){
     node.style.removeProperty('--moving-sway');
     node.style.removeProperty('--moving-bob');
    }
   }
  }
  const unsubscribe=subscribePlaybackClock(sync);
  document.addEventListener('visibilitychange',sync);
  sync();
  return()=>{
   unsubscribe();
   document.removeEventListener('visibilitychange',sync);
   stop();
  };
 },[active,beatSync,bpm,offset,playing,reduced,trackId]);

 return <div className="moving-icons-scene" ref={host} aria-hidden="true">
  {highlight}
  <div className="icon-scene-drift"/><div className="icon-scene-pulse"/>
  <div className="moving-icons-grid">
   {icons.map((row,y)=>row.map((name,x)=>{
    const band=bands[x];
    return <span key={`${y}-${x}`} className="moving-icons-cell" style={{
     '--moving-level':`var(--moving-level-${band},0)`,
     '--moving-lift':y===1?'-.9rem':'-1.65rem',
     '--moving-tilt':(x+y)%2?'12deg':'-12deg',
    } as CSSProperties}>
     <AssetIcon name={name} className="moving-icons-glyph" motion={false}/>
     <AssetIcon name={row[(x+1)%row.length]} className="moving-icons-glyph" motion={false}/>
     <i className="icon asset-icon moving-icons-morph"/>
    </span>;
   }))}
  </div>
 </div>;
}
