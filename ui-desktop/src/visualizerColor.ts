import {useEffect,useSyncExternalStore} from 'react';
import {getVisualizerHDR,probeVisualizerHDR,subscribeVisualizerHDR} from './visualizerHDR';

const p3 = '(color-gamut: p3)';
const rec2020 = '(color-gamut: rec2020)';
const highRange = '(dynamic-range: high)';
const queries = [p3, rec2020, highRange];

export function visualizerColorCapabilities(matches: (query: string) => boolean, supports: (property: string, value: string) => boolean, gpu=false) {
 return {
  wideGamut: (matches(p3) || matches(rec2020)) && supports('background-image', 'linear-gradient(in display-p3, red, blue)'),
  hdr: matches(highRange) && supports('dynamic-range-limit', 'no-limit')
   ? supports('background-image', 'radial-gradient(color(rec2100-pq .62 .60 .57), transparent)') ? 'css' : gpu ? 'gpu' : false
   : false,
 };
}

function subscribe(change: () => void) {
 if (typeof matchMedia !== 'function') return () => {};
 const media = queries.map(query => matchMedia(query));
 media.forEach(query => query.addEventListener('change', change));
 const stopHDR=subscribeVisualizerHDR(change);
 return () => {media.forEach(query => query.removeEventListener('change', change));stopHDR();};
}

function snapshot() {
 const matches=(query:string)=>typeof matchMedia === 'function' && matchMedia(query).matches;
 const {wideGamut, hdr} = visualizerColorCapabilities(matches,
  (property, value) => typeof CSS !== 'undefined' && CSS.supports(property, value),getVisualizerHDR());
 return (wideGamut ? 1 : 0) | (hdr==='css' ? 2 : hdr==='gpu' ? 4 : 0) | (matches(highRange) ? 8 : 0);
}

export function useVisualizerColor(enabled: boolean) {
 const flags = useSyncExternalStore(subscribe, snapshot);
 const high=Boolean(flags&8);
 const hdr=flags&2?'css':flags&4?'gpu':false;
 useEffect(()=>{if(enabled&&high&&!hdr&&typeof CSS!=='undefined'&&CSS.supports('dynamic-range-limit','no-limit'))probeVisualizerHDR();},[enabled,high,hdr]);
 return {wideGamut: Boolean(flags & 1), hdr, highRange: high};
}
