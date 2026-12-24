import type {CSSProperties} from 'react';
import {readableInk,contrast,luminance,secondaryInk} from './appearance';
import type {Palette,Preferences} from './types';
const mix=(a:string,b:string,t:number)=>'#'+[1,3,5].map(i=>Math.round(parseInt(a.slice(i,i+2),16)*(1-t)+parseInt(b.slice(i,i+2),16)*t).toString(16).padStart(2,'0')).join('');
/** Retain the design's hue in both tones while bounding their surface contrast. */
export function transportTones(palette:Palette|null){
 const surface=palette?.background??'#f7fbff',accent=palette?.accent??'#0064df',ink=palette?.text??'#12202a';
 let fill=mix(ink,accent,.34),stroke=mix(surface,accent,.48);
 for(let i=0;i<40&&contrast(fill,surface)<4.5;i++)fill=mix(fill,ink,.12);
 for(let i=0;i<40&&contrast(stroke,surface)<3;i++)stroke=mix(stroke,ink,.08);
 // Avoid two nearly identical colors when an extreme custom accent is used.
 for(let i=0;i<30&&contrast(fill,stroke)<1.4;i++)fill=mix(fill,ink,.12);
 return {fill,stroke};
}
/** A player owns its palette; browsing a different release cannot recolor it. */
export function playerTheme(palette:Palette|null):CSSProperties{
 const accent=palette?.accent??'#0064df',ink=palette?.text??'#12202a',tones=transportTones(palette);
 const surface=palette?.background??'#f7fbff',blob=palette?.blob??'#e6f1fc';
 const dark=luminance(surface)<.18;
 return {
  colorScheme:dark?'dark':'light',
  '--surface-color':surface,
  '--blob-color':blob,
  '--accent':accent,'--accent-ink':readableInk(accent),'--ink':ink,
  '--playback-tone':accent,'--icon-fill':ink,'--icon-stroke':ink,
  '--fade-transport-fill':tones.fill,'--fade-transport-stroke':tones.stroke,
  '--fade-transport-top':mix(tones.fill,ink,.08),'--fade-transport-bottom':tones.fill,
  '--transport-fill':'var(--fade-transport-fill)','--transport-stroke':'var(--fade-transport-stroke)',
  '--transport-top':'var(--fade-transport-top)','--transport-bottom':'var(--fade-transport-bottom)',
  '--control-surface':'color-mix(in srgb,var(--surface-color) 78%,var(--blob-color))',
  '--control-border':'color-mix(in srgb,var(--ink) 18%,transparent)',
  '--fade-secondary-ink':secondaryInk(ink,surface,blob,dark),'--secondary-ink':'var(--fade-secondary-ink)',
  color:ink,background:'var(--surface-color)',
 } as CSSProperties;
}

export const miniCoverColors=(preferences:Preferences)=>preferences.mini_player_cover_colors!==false;
const channels=(color:string)=>[1,3,5].map(i=>parseInt(color.slice(i,i+2),16));
const colorful=(color:string)=>{const c=channels(color),hi=Math.max(...c);return hi>=32&&(hi-Math.min(...c))/hi>=.18;};
/** The color's hue at a chosen strength, with saturation kept comfortable. */
function toned(color:string,peak:number){
 const c=channels(color),hi=Math.max(1,...c),floor=Math.max(.38,Math.min(...c)/hi);
 const lo=Math.min(...c),range=Math.max(1,hi-lo);
 return '#'+c.map(v=>Math.round(peak*(floor+(v-lo)/range*(1-floor))).toString(16).padStart(2,'0')).join('');
}
const hueDistance=(a:string,b:string)=>{const x=channels(toned(a,200)),y=channels(toned(b,200));return x.reduce((sum,v,i)=>sum+(v-y[i])**2,0);};
/** Rich surfaces from the cover itself, independent of the interface theme.
 * Null without artwork, so the Mini Player keeps the theme's colors. */
export function coverPalette(art:Palette|null):Palette|null{
 if(!art)return null;
 const text='#faf6f0',found=[art.accent,...(art.swatches??[]),art.blob].filter(color=>/^#[\da-f]{6}$/i.test(color)&&colorful(color));
 // Gray covers stay gray instead of borrowing an unrelated hue.
 if(!found.length)return {background:'#2b2d32',blob:'#44474f',accent:'#d6d8de',text};
 const main=found[0],second=found.reduce((best,color)=>hueDistance(main,color)>hueDistance(main,best)?color:best,main);
 // The second color leads the controls and only warms or cools the surface;
 // opposite hues at full strength blend into mud.
 let background=toned(main,92),blob=mix(toned(main,122),toned(second,122),.3),accent=toned(second,236);
 for(let n=0;n<40&&contrast(text,background)<7;n++)background=mix(background,'#000000',.05);
 for(let n=0;n<40&&contrast(text,blob)<5.5;n++)blob=mix(blob,'#000000',.05);
 for(let n=0;n<40&&Math.min(contrast(accent,background),contrast(accent,blob))<4.5;n++)accent=mix(accent,'#ffffff',.08);
 return {background,blob,accent,text};
}
