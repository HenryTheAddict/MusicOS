export type VibeArt={version:1|2|3;hue:number;energy:number;shape:number;seed:number;variant:number;tempo:number|null};
export function parseVibe(choice?:string|null):VibeArt|null {try{if(!choice?.startsWith('vibe/')||choice.length>1024)return null;const a=JSON.parse(atob(choice.slice(5).replaceAll('-','+').replaceAll('_','/'))) as VibeArt;return [1,2,3].includes(a.version)&&Number.isFinite(a.hue)&&a.hue>=0&&a.hue<360&&Number.isFinite(a.energy)&&a.energy>=0&&a.energy<=1&&[0,1,2].includes(a.shape)&&[a.seed,a.variant].every(v=>Number.isInteger(v)&&v>=0&&v<=4294967295)&&(a.tempo===null||(Number.isFinite(a.tempo)&&a.tempo>=20&&a.tempo<=300))?a:null;}catch{return null;}}
export function encodeVibe(a:VibeArt){return `vibe/${btoa(JSON.stringify(a)).replaceAll('+','-').replaceAll('/','_').replaceAll('=','')}`;}
const cache=new Map<string,string>();
export function vibeCover(choice?:string|null){const a=parseVibe(choice);if(!a)return undefined;if(cache.has(choice!))return cache.get(choice!);if(a.version===3)return remember(choice!,posterCover(a));const h=a.hue,s=65+a.energy*25;const color=(shift:number,l=55)=>`hsl(${(h+shift)%360} ${s}% ${l}%)`;const offset=a.seed%51-25;
 const points=Array.from({length:16},(_,i)=>{const theta=i*Math.PI/8,r=i%2?145:180;return [256+Math.cos(theta)*r,256+Math.sin(theta)*r];});
 const path=points.map((p,i)=>{const next=points[(i+1)%16];return `${i?'Q':'M'}${i?`${p[0]},${p[1]} `:''}${(p[0]+next[0])/2},${(p[1]+next[1])/2}`;}).join(' ')+' Z';
 let content=a.shape===2?`<path d="${path}" fill="url(#g)"/>`:`<g filter="url(#blur)"><ellipse cx="${160+offset}" cy="180" rx="200" ry="${180+a.energy*50}" fill="${color(0)}"/><ellipse cx="360" cy="340" rx="210" ry="190" fill="${color(110)}"/><ellipse cx="150" cy="420" rx="150" ry="170" fill="${color(235)}"/></g>`;
 if(a.version===2){
  const style=a.variant%4;
  if(style===1)content=`<g filter="url(#blur)">${Array.from({length:6},(_,i)=>`<ellipse cx="${70+(i%3)*180+offset}" cy="${100+Math.floor(i/3)*310}" rx="${140+(i%2)*40}" ry="${100+a.energy*65}" fill="${color(i*55)}"/>`).join('')}</g>`;
  if(style===2)content=`<g filter="url(#blur)" fill="none" stroke-linecap="round"><path d="M-50 70 Q250 450 560 100" stroke="${color(0)}" stroke-width="180"/><path d="M-50 250 Q250 -20 560 400" stroke="${color(95)}" stroke-width="140"/><path d="M-30 470 Q250 130 560 540" stroke="${color(230)}" stroke-width="170"/></g>`;
  if(style===3)content=`<g filter="url(#blur)"><ellipse cx="130" cy="130" rx="230" ry="190" fill="${color(0)}"/><ellipse cx="380" cy="420" rx="220" ry="210" fill="${color(110)}"/></g><path d="${path}" fill="url(#g)" opacity=".75" transform="translate(92 90) scale(.65)"/>`;
 }
 const svg=`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs><filter id="blur"><feGaussianBlur stdDeviation="48"/></filter><linearGradient id="g" x2="0.7" y2="1"><stop stop-color="${color(0)}"/><stop offset=".5" stop-color="${color(65)}"/><stop offset="1" stop-color="${color(150)}"/></linearGradient></defs><rect width="512" height="512" fill="${a.shape===2?color(155,65):color(35,93)}"/>${content}</svg>`;
 return remember(choice!,svg);
}
function remember(choice:string,svg:string){const result=`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;if(cache.size>=64)cache.delete(cache.keys().next().value!);cache.set(choice,result);return result;}

/** Flat, print-like covers. The mix picks the color, the song order picks the
 *  composition, energy sets how bold it is and tempo how often shapes repeat. */
function posterCover(art:VibeArt){
 let state=(art.seed^Math.imul(art.variant+1,2654435761))>>>0;
 const random=()=>{state=(state+0x6D2B79F5)>>>0;let t=state;t=Math.imul(t^(t>>>15),t|1);t^=t+Math.imul(t^(t>>>7),t|61);return ((t^(t>>>14))>>>0)/4294967296;};
 const color=(shift:number,saturation:number,light:number)=>`hsl(${Math.round((art.hue+shift+360)%360)} ${saturation}% ${light}%)`;
 const night=random()<.55,deep=color(-8,48,15),paper=color(32,62,90);
 const ground=night?deep:paper,ink=night?paper:deep;
 // Cool mixes get a warm counterpoint; drifting further along the wheel turns them violet.
 const main=color(0,76,night?60:54),warm=art.hue>=170&&art.hue<300?`hsl(36 88% ${night?68:60}%)`:color(28,84,night?70:64),cool=color(-22,58,night?40:42);
 const repeat=Math.round(Math.min(1,Math.max(0,((art.tempo??105)-60)/110))*3),energy=art.energy;
 const style=(art.seed%5+art.variant)%5;
 const circle=(x:number,y:number,r:number,fill:string)=>`<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${r.toFixed(1)}" fill="${fill}"/>`;
 let content='';
 if(style===0){
  content=circle(150+random()*212,175+random()*50,92+energy*50,main);
  [cool,warm,ink].forEach((fill,layer)=>{const base=300+layer*68,height=18+energy*38,phase=random()*6.28,cycles=1+repeat*.5;
   const line=Array.from({length:33},(_,i)=>`${i*16},${(base+Math.sin(i/32*6.28*cycles+phase)*height).toFixed(1)}`).join(' L');content+=`<path d="M${line} L512,512 L0,512 Z" fill="${fill}"/>`;});
 }else if(style===1){
  const x=random()<.5?0:512,y=random()<.5?0:512,rings=6+repeat,fills=[main,ground,warm,ground,cool,ground];
  for(let i=0;i<rings;i++)content+=circle(x,y,640-i*(590/rings),fills[i%fills.length]);
  content+=circle(512-x+(x?1:-1)*120,512-y+(y?1:-1)*120,44+energy*26,ink);
 }else if(style===2){
  const bars=7+repeat,width=512/(bars+1),phase=random()*6.28;
  for(let i=0;i<bars;i++){const height=90+(.35+.65*Math.abs(Math.sin(i*.75+phase)))*(170+energy*160);content+=`<rect x="${(width*(i+.66)).toFixed(1)}" y="${(256-height/2).toFixed(1)}" width="${(width*.68).toFixed(1)}" height="${height.toFixed(1)}" rx="${(width*.34).toFixed(1)}" fill="${[main,warm,main,cool][i%4]}"/>`;}
 }else if(style===3){
  const count=3+Math.min(2,repeat),size=512/count;
  for(let row=0;row<count;row++)for(let column=0;column<count;column++){const x=column*size,y=row*size,fills=[main,warm,cool,ink],turn=Math.floor(random()*4)*90,pick=Math.floor(random()*4);
   content+=`<g transform="translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${turn} ${(size/2).toFixed(1)} ${(size/2).toFixed(1)})">${random()<.3?`<rect width="${(size+.5).toFixed(1)}" height="${(size+.5).toFixed(1)}" fill="${fills[(pick+1)%3]}"/>`:''}<path d="M-.6,-.6 H${size.toFixed(1)} A${size.toFixed(1)},${size.toFixed(1)} 0 0 1 -.6,${size.toFixed(1)} Z" fill="${fills[pick]}"/></g>`;}
 }else{
  const petals=6+repeat*2,turn=random()*60,length=140+energy*34;
  for(let i=0;i<petals;i++)content+=`<ellipse cx="256" cy="${256-length*.72}" rx="${(330/petals+14).toFixed(1)}" ry="${(length*.66).toFixed(1)}" fill="${[main,warm][i%2]}" transform="rotate(${(turn+i*360/petals).toFixed(1)} 256 256)"/>`;
  content+=circle(256,256,62+energy*18,ink)+circle(256,256,22,main);
 }
 return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><rect width="512" height="512" fill="${ground}"/>${content}</svg>`;
}
/** A stable number for a set of choices, so the same mix always draws the same cover. */
export function coverSeed(value:string){let hash=2166136261;for(let i=0;i<value.length;i++)hash=Math.imul(hash^value.charCodeAt(i),16777619)>>>0;return hash;}
