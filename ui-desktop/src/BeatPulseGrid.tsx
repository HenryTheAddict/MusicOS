import {useEffect,useLayoutEffect,useRef,useState} from 'react';
import {AssetIcon} from './AssetIcon';
import {useIconLights,type IconLight} from './iconLights';
import {iconBackdropMotion} from './iconBackdropMotion';
import {clockPosition,currentPlaybackClock,subscribePlaybackClock} from './playbackFeed';
import {prepareSvgMorph} from './svgMorph';

const beatLead=.1;
export function beatPosition(position:number,bpm?:number,offset=0){
 return Number.isFinite(position)&&Number.isFinite(offset)&&bpm!==undefined&&Number.isFinite(bpm)&&bpm>=20&&bpm<=400?(position-offset)*bpm/60+beatLead:null;
}
export function ripplePulse(beat:number|null,distance:number,attack=0){
 if(beat===null)return 0;
 const phase=((beat-distance*.16)%1+1)%1;
 const decay=Math.max(0,1-phase/.65)**2;
 if(phase>1-attack){
  const rise=1-(1-phase)/attack;
  return Math.max(decay,rise*rise*(3-2*rise));
 }
 return decay;
}
export function rippleGlow(beat:number|null,distance:number,strength:number,attack:number){
 return beat===null?strength:.24*strength+Math.min(.32,.76*strength)*ripplePulse(beat,distance,attack);
}
export function downbeatGlyph(beat:number|null,index:number){
 if(beat===null||beat<0)return 0;
 const bar=Math.floor(beat/4),group=index%7;
 return Math.max(0,Math.floor((bar+6-group)/7))%3;
}
export function gridSize(width:number,height:number){return {columns:Math.max(1,Math.min(16,Math.floor(width/104))),rows:Math.max(1,Math.min(10,Math.floor(height/104)))};}
const glyphs=['Song','hearted','play','Album','Sparklist','Lossless','Playlist'];
type BeatPulseGridProps = {
  beatSync?: boolean;
  bpm?: number;
  offset?: number;
  trackId?: number;
  playing: boolean;
  active: boolean;
  reduced: boolean;
  /** Draw the icons brighter than ordinary white. */
  hdr?: boolean;
};

export default function BeatPulseGrid({
  beatSync = true, bpm, offset, trackId, playing, active, reduced, hdr = false,
}: BeatPulseGridProps) {
 const host = useRef<HTMLDivElement>(null);
 const backdropHost = useRef<HTMLDivElement>(null);
 const canvas = useRef<HTMLCanvasElement>(null);
 const glyphPlayback = useRef<{trackId?:number;paused?:boolean;heldBar?:number}>({});
 const [size, setSize] = useState({ columns: 3, rows: 3 });

 const paintLights = useIconLights(backdropHost, canvas, '.beat-pulse-cell', glyphs, hdr, `${size.columns}x${size.rows}`);

 useEffect(() => {
  const grid = host.current;
  if (!grid) return;
  const observer = new ResizeObserver(([entry]) => {
   const next = gridSize(entry.contentRect.width, entry.contentRect.height);
   setSize(current => current.columns === next.columns && current.rows === next.rows ? current : next);
  });
  observer.observe(grid);
  return () => observer.disconnect();
 }, []);

 useLayoutEffect(() => {
  const grid = host.current;
  const scene = backdropHost.current;
  if (!grid || !scene) return;
  const backdrop=iconBackdropMotion(scene);
  const radius=Math.max(1,Math.hypot((size.columns-1)/2,(size.rows-1)/2));
  const cells=Array.from(grid.children,(node,index)=>{
   const x=index%size.columns-(size.columns-1)/2;
   const y=Math.floor(index/size.columns)-(size.rows-1)/2;
   const distance=Math.hypot(x,y);
   const icons=Array.from(node.querySelectorAll<HTMLElement>('.asset-icon'));
   const morph=node.querySelector<HTMLElement>('.beat-pulse-morph')!;
   const depth=1-distance/radius;
   const wave=icons.find(icon=>icon.dataset.icon==='Lossless')?.querySelector('path');
   const selected=icons.findIndex(icon=>icon.dataset.beatSelected==='true');
   return {replaced:undefined as string|undefined,changed:0,node:node as HTMLElement,icons,morph,wave,depth,pulse:-1,drive:-1,x:x/(distance||1),y:y/(distance||1),distance,rotation:Math.sin(index*2.4)*8,selected};
  });
  let frame:number|undefined;
  let previousFrame:number|undefined;
  let resting=false;
  const envelope=[0,0,0];
  const morphs=new Map<HTMLElement,(now:number)=>boolean>();
  function clearMorph(host:HTMLElement) {
   morphs.delete(host);
   delete host.dataset.morphing;
   host.replaceChildren();
  }
  const paint=(animated:boolean,now=0)=>{
   const clock=currentPlaybackClock();
   const beat=animated&&beatSync?beatPosition(clockPosition(clock,now),bpm,offset):null;
   const rippleBeat=beat===null?null:beat-beatLead;
   const attack=Math.min(.65,.08*(bpm??0)*clock.speed/60);
   const bar=beat===null?undefined:Math.floor(beat/4);
   if(animated){
    if(glyphPlayback.current.trackId!==trackId)glyphPlayback.current={trackId};
    if(glyphPlayback.current.paused){
     glyphPlayback.current.paused=false;
     glyphPlayback.current.heldBar=bar;
    }
    if(glyphPlayback.current.heldBar!==bar)glyphPlayback.current.heldBar=undefined;
   }
   const holdGlyphs=!animated||(bar!==undefined&&glyphPlayback.current.heldBar===bar);
   const elapsed=previousFrame===undefined?16:Math.max(0,Math.min(80,now-previousFrame));
   previousFrame=animated?now:undefined;
   for(let i=0;i<envelope.length;i++){
    const level=clock.levels[i]??0;
    const target=Number.isFinite(level)?Math.max(0,Math.min(1,level)):0;
    const response=target>envelope[i]?38:145;
    envelope[i]=animated?envelope[i]+(target-envelope[i])*(1-Math.exp(-elapsed/response)):0;
   }
   const energy=Math.hypot(...envelope)/Math.sqrt(envelope.length);
   grid.style.setProperty('--beat-energy',energy.toFixed(3));
   const backdropPulse=backdrop(energy,ripplePulse(rippleBeat,0,attack),animated?elapsed:0);
   morphs.forEach((render,host)=>{if(!render(now))clearMorph(host);});
   cells.forEach((cell,index)=>{
    const band=envelope[index%envelope.length];
    const strength=.6*energy+.4*band;
    const targetPulse=Math.round(rippleGlow(rippleBeat,cell.distance,strength,attack)*256)/256;
    const maxStep=Math.round(.006*elapsed*256)/256;
    const pulse=rippleBeat===null||cell.pulse<0?targetPulse:Math.max(cell.pulse-maxStep,Math.min(cell.pulse+maxStep,targetPulse));
    if(pulse!==cell.pulse){
     const scale=.68+cell.depth*.32+pulse*.32;
     cell.node.style.transform=`translate(${cell.x*pulse*12}px,${cell.y*pulse*12}px) scale(${scale}) rotate(${cell.rotation}deg)`;
     cell.node.style.opacity=String(Math.min(1,.3+cell.depth*.31+pulse*.55));
     cell.node.style.setProperty('--beat-glow',String(pulse));
     cell.pulse=pulse;
    }
    const selected=holdGlyphs?Math.max(0,cell.selected):downbeatGlyph(beat,index);
    const name=cell.icons[selected].dataset.icon;
    const secondThump=name==='hearted'&&rippleBeat!==null ? .38*ripplePulse(rippleBeat-.18,cell.distance,attack)*strength : 0;
    const drive=Math.round(Math.min(1,pulse+secondThump)*64)/64;
    if(drive!==cell.drive||selected!==cell.selected){
     cell.node.style.setProperty('--glyph-drive',String(drive));
     if(name==='Lossless'&&cell.wave){
      const bend=8+5*drive;
      cell.wave.setAttribute('d',`M4,16 C8,16 8,${16-bend} 12,${16-bend} C16,${16-bend} 16,${16+bend} 20,${16+bend} C24,${16+bend} 24,16 28,16`);
     }
     cell.drive=drive;
    }
    if(selected!==cell.selected){
     const previous=cell.icons[cell.selected];
     const next=cell.icons[selected];
     clearMorph(cell.morph);
     cell.replaced=animated?previous?.dataset.icon:undefined;cell.changed=now;
     // Only a couple of icons morph at once. Other changes keep the lighter CSS reveal.
     if(animated&&morphs.size<2&&previous?.firstElementChild&&next.firstElementChild){
      try {
       const render=prepareSvgMorph(cell.morph,previous.innerHTML,next.innerHTML,260);
       if(render){render(now);morphs.set(cell.morph,render);}
       else clearMorph(cell.morph);
      } catch {
       clearMorph(cell.morph);
      }
     }
     if(previous){previous.style.opacity='0';delete previous.dataset.beatSelected;}
     else cell.icons.forEach(icon=>{icon.style.opacity='0';});
     next.style.opacity='1';
     next.dataset.beatSelected='true';
     cell.selected=selected;
    }
   });
   if(hdr)paintLights(cells.map((cell):IconLight=>{
    const name=cell.icons[cell.selected].dataset.icon!,pulse=cell.pulse,swell=1+.14*backdropPulse;
    return {
     name,from:animated?cell.replaced:undefined,mix:(now-cell.changed)/180,morph:morphs.has(cell.morph)?cell.morph:undefined,
     x:cell.x*pulse*12*swell,y:cell.y*pulse*12*swell,angle:cell.rotation*Math.PI/180,
     scale:(.68+cell.depth*.32+pulse*.32)*swell*(name==='hearted'?1+.3*cell.drive:1),
     stretch:name==='Lossless'?1+.625*cell.drive:1,
     opacity:Math.min(1,.3+cell.depth*.31+pulse*.55),glow:pulse/.56,
    };
   }),now,!animated);
  };
  function stop() {
   if (frame === undefined) return;
   cancelAnimationFrame(frame);
   frame = undefined;
  }

  function tick(now: number) {
   paint(true, now);
   frame = requestAnimationFrame(tick);
  }

  const sync=()=> {
   const clock = currentPlaybackClock();
   const available = active && !reduced && !document.hidden && trackId !== undefined && clock.trackId === trackId;
   if (available && playing && clock.playing) {
    resting=false;
    grid.removeAttribute('data-settling');
    if (frame === undefined) frame = requestAnimationFrame(tick);
   } else {
    grid.toggleAttribute('data-settling',available);
    if(resting)return;
    resting=true;
    if(available&&glyphPlayback.current.trackId===trackId)glyphPlayback.current.paused=true;
    stop();
    morphs.forEach((_,host)=>clearMorph(host));
    paint(false);
   }
  };

  sync();
  const unsubscribe = subscribePlaybackClock(sync);
  document.addEventListener('visibilitychange', sync);
  return () => {
   stop();
   unsubscribe();
   morphs.forEach((_,host)=>clearMorph(host));
   document.removeEventListener('visibilitychange', sync);
  };
 }, [size, beatSync, bpm, offset, trackId, playing, active, reduced, hdr, paintLights]);
 const gridStyle={gridTemplateColumns:`repeat(${size.columns},1fr)`,gridTemplateRows:`repeat(${size.rows},1fr)`};
 return <div className="beat-pulse-scene" ref={backdropHost} aria-hidden="true">
  <div className="icon-scene-drift"/><div className="icon-scene-pulse"/>
  <div ref={host} className="beat-pulse-grid" style={gridStyle}>
   {Array.from({length:size.columns*size.rows},(_,index)=>(
    <div className="beat-pulse-cell" key={index}>
     {[0,1,2].map(slot=>{
      const name=glyphs[(index*2+slot)%glyphs.length];
      return <AssetIcon key={name} name={name} motion={false}/>;
     })}
     <i className="icon beat-pulse-morph" />
    </div>
   ))}
  </div>
  {hdr && <canvas ref={canvas} className="visualizer-hdr-canvas" />}
 </div>;
}
