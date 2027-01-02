import {useEffect,useRef,type RefObject} from 'react';
import {solidAssetIcon} from './AssetIcon';
import {configure,disableHDR,getContext,visualizerDevice} from './visualizerHDR';
import {decode,encode} from './visualizerHighlight';

/** One icon of a scene, placed relative to the middle of its cell. */
export type IconLight={
 name:string;
 /** Set while the icon turns into another one; its shape is read from the page. */
 morph?:HTMLElement;
 /** The icon this one replaces, and how far the change has come. */
 from?:string;mix?:number;
 x:number;y:number;scale:number;angle:number;stretch:number;
 opacity:number;
 /** 0 is a resting icon, 1 the height of a beat. */
 glow:number;
};
type Cell={x:number;y:number;size:number;shown:boolean;tinted:boolean;behind:boolean};
type Lights={paint(next:IconLight[],now:number,settle:boolean):void;refresh():void;destroy():void};

/** Icon brightness, where 1 is ordinary white. */
export const iconLight=(glow:number)=>1.3+1.7*Math.min(1,Math.max(0,glow))**1.4;
/** Computed colors are `rgb(…)` in 0–255 or `color(srgb …)` in 0–1. */
export function linearColor(value:string):[number,number,number]{
 const parts=value.match(/-?[\d.]+(?:e-?\d+)?/gi)?.map(Number)??[];
 const unit=value.startsWith('color(')?1:255;
 return parts.length<3?[1,1,1]:[0,1,2].map(i=>decode(Math.min(1,Math.max(0,parts[i]/unit)))) as [number,number,number];
}

const tile=160,margin=4,columns=4,rows=4,morphSlots=2,floats=12,settleTime=180;
// GPUTextureUsage and GPUBufferUsage flags, by their fixed WebGPU values.
const usage={atlas:2|4|16,uniform:8|64,vertex:8|32};
const shader=`
struct In{@location(0)place:vec4<f32>,@location(1)light:vec4<f32>,@location(2)more:vec4<f32>};
struct Out{@builtin(position)position:vec4<f32>,@location(0)uv:vec2<f32>,@location(1)@interpolate(flat)light:vec4<f32>};
@group(0)@binding(0)var<uniform> view:vec4<f32>;
@group(0)@binding(1)var atlas:texture_2d<f32>;
@group(0)@binding(2)var smooth_:sampler;
@vertex fn vs(@builtin(vertex_index)i:u32,v:In)->Out{
 let corner=vec2(f32(i&1u),f32(i>>1u));
 let local=(corner-0.5)*v.place.z*vec2(1.,v.more.y);
 let turn=vec2(cos(v.place.w),sin(v.place.w));
 let at=v.place.xy+vec2(local.x*turn.x-local.y*turn.y,local.x*turn.y+local.y*turn.x);
 let slot=vec2(v.more.x%4.,floor(v.more.x/4.));
 return Out(vec4(at/view.xy*vec2(2.,-2.)+vec2(-1.,1.),0.,1.),(slot+corner)/4.,v.light);
}
@fragment fn fs(v:Out)->@location(0)vec4<f32>{
 let alpha=textureSample(atlas,smooth_,v.uv).a*v.light.a;
 return vec4(v.light.rgb*alpha,alpha);
}`;

async function createLights(scene:HTMLElement,canvas:HTMLCanvasElement,selector:string,names:string[],gpu:GPUDevice):Promise<Lights>{
 const context=getContext(canvas);
 if(!context||!configure(context,gpu))throw Error('HDR canvas is unavailable');
 const atlas=gpu.createTexture({size:[tile*columns,tile*rows],format:'rgba8unorm',usage:usage.atlas});
 const sheet=document.createElement('canvas');sheet.width=sheet.height=tile;
 const pen=sheet.getContext('2d')!;
 const place=(slot:number)=>gpu.queue.copyExternalImageToTexture({source:sheet},{texture:atlas,origin:[slot%columns*tile,Math.floor(slot/columns)*tile],premultipliedAlpha:true},[tile,tile]);
 const unit=tile/(32+margin*2);
 const images=await Promise.all(names.map(async name=>{
  const image=new Image();
  image.src='data:image/svg+xml,'+encodeURIComponent(solidAssetIcon(name));
  await image.decode();
  return image;
 }));
 images.forEach((image,slot)=>{pen.clearRect(0,0,tile,tile);pen.drawImage(image,margin*unit,margin*unit,32*unit,32*unit);place(slot);});
 function drawMorph(host:HTMLElement,slot:number){
  pen.clearRect(0,0,tile,tile);
  pen.save();pen.scale(unit,unit);pen.translate(margin,margin);pen.lineCap=pen.lineJoin='round';
  for(const shape of host.querySelectorAll('path')){
   const path=new Path2D(shape.getAttribute('d')??''),visible=(name:string)=>!/^(none|transparent|rgba\(.*,\s*0\))$/.test(shape.getAttribute(name)??'none');
   pen.globalAlpha=Number(shape.getAttribute('opacity')??1);
   if(visible('fill'))pen.fill(path,shape.getAttribute('fill-rule')==='evenodd'?'evenodd':'nonzero');
   if(visible('stroke')){pen.lineWidth=Number(shape.getAttribute('stroke-width')??1);pen.stroke(path);}
  }
  pen.restore();place(slot);
 }

 const module=gpu.createShaderModule({code:shader});
 const blend={srcFactor:'one',dstFactor:'one-minus-src-alpha'} as const;
 const pipeline=gpu.createRenderPipeline({
  layout:'auto',
  vertex:{module,entryPoint:'vs',buffers:[{arrayStride:floats*4,stepMode:'instance',attributes:[0,1,2].map(i=>({shaderLocation:i,offset:i*16,format:'float32x4' as const}))}]},
  fragment:{module,entryPoint:'fs',targets:[{format:'rgba16float',blend:{color:blend,alpha:blend}}]},
  primitive:{topology:'triangle-strip'},
 });
 const view=gpu.createBuffer({size:16,usage:usage.uniform});
 const bind=gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[
  {binding:0,resource:{buffer:view}},{binding:1,resource:atlas.createView()},
  {binding:2,resource:gpu.createSampler({magFilter:'linear',minFilter:'linear'})},
 ]});
 let cells:Cell[]=[],data=new Float32Array(0),buffer:GPUBuffer|undefined;
 let inks=[[1,1,1],[1,1,1]],dim=1,frames=0;
 const player=scene.closest('.expanded-player');
 let current:IconLight[]=[],shown:IconLight[]=[],timer=0,dead=false;
 const grid=scene.querySelector<HTMLElement>(selector)!.parentElement!;

 function readColors(){
  const nodes=scene.querySelectorAll<HTMLElement>(selector);
  inks=[nodes[0],nodes[2]??nodes[0]].map(node=>linearColor(getComputedStyle(node).color));
 }
 function measure(){
  const width=scene.clientWidth,height=scene.clientHeight,ratio=Math.min(2,devicePixelRatio||1);
  const w=Math.max(1,Math.round(width*ratio)),h=Math.max(1,Math.round(height*ratio));
  if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h;}
  gpu.queue.writeBuffer(view,0,new Float32Array([width||1,height||1,0,0]));
  dim=Number(getComputedStyle(grid).opacity);
  // Icons step back behind the song's name and, with lyrics open, behind the words.
  const origin=scene.getBoundingClientRect(),zoom=origin.width/(width||1)||1;
  const covered=Array.from(player?.querySelectorAll(dim<.9?'.lyrics-pane,.expanded-player-art':'.expanded-player-copy:not([aria-hidden=true])')??[],node=>{
   const box=node.getBoundingClientRect(),trim=node.matches('.lyrics-pane')?box.height*.2:0;
   return {left:(box.left-origin.left)/zoom,right:(box.right-origin.left)/zoom,top:(box.top+trim-origin.top)/zoom,bottom:(box.bottom-trim-origin.top)/zoom};
  }).filter(box=>box.right>box.left);
  cells=Array.from(scene.querySelectorAll<HTMLElement>(selector),(node,index)=>{
   const x=grid.offsetLeft+node.offsetLeft+node.offsetWidth/2,y=grid.offsetTop+node.offsetTop+node.offsetHeight/2,size=node.offsetWidth;
   return {x,y,size,shown:getComputedStyle(node).visibility!=='hidden',tinted:index%3===2,
    behind:covered.some(box=>x>box.left-size&&x<box.right+size&&y>box.top-size&&y<box.bottom+size)};
  });
  readColors();
  const size=Math.max(1,cells.length)*2*floats;
  if(data.length!==size){
   data=new Float32Array(size);buffer?.destroy();
   buffer=gpu.createBuffer({size:size*4,usage:usage.vertex});
  }
 }
 function draw(icons:IconLight[]){
  if(dead||!buffer)return;
  try{
   let count=0,morphs=0;
   const add=(slot:number,icon:IconLight,cell:Cell,opacity:number)=>{
    const light=cell.behind?1:iconLight(icon.glow),ink=inks[cell.tinted?1:0];
    data.set([cell.x+icon.x,cell.y+icon.y,cell.size*icon.scale*(1+margin/16),icon.angle,
     encode(ink[0]*light),encode(ink[1]*light),encode(ink[2]*light),opacity*(cell.behind?.14:dim>.9?1:.6),slot,icon.stretch,0,0],count++*floats);
   };
   icons.forEach((icon,index)=>{
    const cell=cells[index];
    if(!cell?.shown)return;
    if(icon.morph?.firstElementChild&&morphs<morphSlots){
     const slot=columns*rows-1-morphs++;
     drawMorph(icon.morph,slot);add(slot,icon,cell,icon.opacity);return;
    }
    const mix=icon.from===undefined?1:Math.min(1,Math.max(0,icon.mix??1));
    if(mix<1)add(names.indexOf(icon.from!),icon,cell,icon.opacity*(1-mix));
    add(names.indexOf(icon.name),icon,cell,icon.opacity*mix);
   });
   gpu.queue.writeBuffer(buffer,0,data,0,count*floats);
   const encoder=gpu.createCommandEncoder();
   const pass=encoder.beginRenderPass({colorAttachments:[{view:context!.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store',clearValue:[0,0,0,0]}]});
   pass.setPipeline(pipeline);pass.setBindGroup(0,bind);pass.setVertexBuffer(0,buffer);pass.draw(4,count);pass.end();
   gpu.queue.submit([encoder.finish()]);
   shown=icons;
  }catch{disableHDR(gpu);}
 }
 function ease(duration:number){
  cancelAnimationFrame(timer);
  const from=shown,start=performance.now();
  const step=(now:number)=>{
   const t=Math.min(1,Math.max(0,(now-start)/duration)),k=1-(1-t)**2;
   readColors();
   draw(current.map((to,i)=>{
    const a=from[i];
    if(!a||t===1)return to;
    const mid=(key:'x'|'y'|'scale'|'angle'|'stretch'|'opacity'|'glow')=>a[key]+(to[key]-a[key])*k;
    return {...to,x:mid('x'),y:mid('y'),scale:mid('scale'),angle:mid('angle'),stretch:mid('stretch'),opacity:mid('opacity'),glow:mid('glow')};
   }));
   if(t<1&&!dead)timer=requestAnimationFrame(step);
  };
  timer=requestAnimationFrame(step);
 }
 measure();
 return {
  paint(next,_now,settle){
   current=next;
   if(settle&&shown.length===next.length){ease(settleTime);return;}
   cancelAnimationFrame(timer);
   // Album colors change slowly; reading them every frame would be wasted work.
   if(frames++%10===0)readColors();
   draw(next);
  },
  refresh(){measure();if(current.length)ease(360);},
  destroy(){dead=true;cancelAnimationFrame(timer);context.unconfigure();atlas.destroy();view.destroy();buffer?.destroy();},
 };
}

/** Draws a scene's icons above ordinary white. The page keeps its own icons
 * and shows them again whenever the HDR canvas is missing or fails. */
export function useIconLights(scene:RefObject<HTMLElement|null>,canvas:RefObject<HTMLCanvasElement|null>,selector:string,names:string[],enabled:boolean,layout:string){
 const lights=useRef<Lights|null>(null),last=useRef<IconLight[]>([]);
 const api=useRef((next:IconLight[],now:number,settle:boolean)=>{last.current=next;lights.current?.paint(next,now,settle);});
 useEffect(()=>{
  const host=scene.current,target=canvas.current,gpu=visualizerDevice();
  if(!enabled||!host||!target||!gpu)return;
  let alive=true,observer:ResizeObserver|undefined,changes:MutationObserver|undefined;
  void createLights(host,target,selector,names,gpu).then(made=>{
   if(!alive){made.destroy();return;}
   lights.current=made;
   host.dataset.iconHdr='true';
   made.paint(last.current,0,false);
   const refresh=()=>made.refresh();
   observer=new ResizeObserver(refresh);observer.observe(host);
   const player=host.closest('.expanded-player');
   if(player){changes=new MutationObserver(refresh);changes.observe(player,{attributes:true,attributeFilter:['data-view','data-visualizer-cover','style']});}
  }).catch(()=>disableHDR(gpu));
  return ()=>{
   alive=false;observer?.disconnect();changes?.disconnect();
   delete host.dataset.iconHdr;
   lights.current?.destroy();lights.current=null;
  };
 },[scene,canvas,selector,names,enabled,layout]);
 return api.current;
}
