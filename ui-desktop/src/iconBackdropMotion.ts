export function iconBackdropMotion(scene:HTMLElement){
 const layer=scene.querySelector<HTMLElement>('.icon-scene-drift')!;
 const flash=scene.querySelector<HTMLElement>('.icon-scene-pulse')!;
 let swell=0,pulse=0,fast=0,slow=0,spread=0,rendered=-1,flashed=-1;
 const ease=(from:number,to:number,elapsed:number,rise:number,fall:number)=>from+(to-from)*(1-Math.exp(-elapsed/(to>from?rise:fall)));
 return (energy:number,beat:number,elapsed:number)=>{
  const target=energy*(.62+.38*beat);
  swell=elapsed?ease(swell,target,elapsed,90,240):0;
  // Accents pulse the backdrop even without a reliable tempo. The meter levels are heavily compressed, so an onset is a
  // short-term rise measured against how much the level usually moves, not against the level itself.
  fast=elapsed?ease(fast,energy,elapsed,25,25):0;
  slow=elapsed?ease(slow,energy,elapsed,500,500):0;
  const rise=fast-slow;
  spread=elapsed?ease(spread,Math.abs(rise),elapsed,1500,1500):0;
  const onset=Math.min(1,Math.max(0,(rise/Math.max(spread,.006)-1.1)*.7));
  pulse=elapsed?ease(pulse,Math.min(1,Math.max(beat*(.45+.85*energy)+.2*energy,onset)),elapsed,30,170):0;
  const value=Math.round(swell*256)/256,beatValue=Math.round(pulse*128)/128;
  if(value!==rendered){
   rendered=value;
   layer.style.setProperty('--icon-drift-swell',String(value));
  }
  if(beatValue!==flashed){
   flashed=beatValue;
   flash.style.setProperty('--icon-backdrop-pulse',String(beatValue));
  }
 };
}
