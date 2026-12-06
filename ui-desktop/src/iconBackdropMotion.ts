export function iconBackdropMotion(scene:HTMLElement){
 const layer=scene.querySelector<HTMLElement>('.icon-scene-drift')!;
 const flash=scene.querySelector<HTMLElement>('.icon-scene-pulse')!;
 let swell=0,pulse=0,rendered=-1,flashed=-1;
 const ease=(from:number,to:number,elapsed:number,rise:number,fall:number)=>from+(to-from)*(1-Math.exp(-elapsed/(to>from?rise:fall)));
 return (energy:number,beat:number,elapsed:number)=>{
  const target=energy*(.62+.38*beat);
  swell=elapsed?ease(swell,target,elapsed,90,240):0;
  pulse=elapsed?ease(pulse,Math.min(1,beat*(.45+.85*energy)+.2*energy),elapsed,30,170):0;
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
