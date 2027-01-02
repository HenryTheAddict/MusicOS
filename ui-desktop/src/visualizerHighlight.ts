const fallback='#858996';
/** Brightness of the color's strongest channel, where 1 is ordinary white. */
const peak=1.9;
const white=.1;
export const decode=(v:number)=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4;
export const encode=(v:number)=>v<=.0031308?v*12.92:1.055*v**(1/2.4)-.055;
// SMPTE ST 2084, with SDR white at 203 nits.
const pq=(v:number)=>{const y=(Math.max(0,v)*203/10000)**.1593017578125;return ((.8359375+18.8515625*y)/(1+18.6875*y))**78.84375;};

/** Keep the cover's hue and lift only its brightness above SDR white. */
export function visualizerHighlight(source:string|undefined):{css:string}{
 const hex=source&&/^#[\da-f]{6}$/i.test(source)?source:fallback;
 const linear=[1,3,5].map(i=>decode(parseInt(hex.slice(i,i+2),16)/255)),strongest=Math.max(...linear);
 const [r,g,b]=linear.map(v=>((strongest?v/strongest:1)*(1-white)+white)*peak);
 const wide=[.6274*r+.3293*g+.0433*b,.0691*r+.9195*g+.0114*b,.0164*r+.088*g+.8956*b];
 return {css:`color(rec2100-pq ${wide.map(v=>pq(v).toFixed(4)).join(' ')})`};
}
