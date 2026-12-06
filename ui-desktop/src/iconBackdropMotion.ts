export function iconBackdropMotion(scene:HTMLElement){
 const layer=scene.querySelector<HTMLElement>('.icon-scene-drift')!;
 let swell=0,rendered=-1;
 return (energy:number,beat:number,elapsed:number)=>{
  const target=energy*(.62+.38*beat);
  swell=elapsed?swell+(target-swell)*(1-Math.exp(-elapsed/(target>swell?90:240))):0;
  const value=Math.round(swell*256)/256;
  if(value===rendered)return;
  rendered=value;
  layer.style.setProperty('--icon-drift-swell',String(value));
 };
}
