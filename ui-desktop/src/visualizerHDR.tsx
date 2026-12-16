import {useEffect,useRef} from 'react';

const getContext = (canvas: HTMLCanvasElement) => canvas.getContext('webgpu') as GPUCanvasContext | null;
const configure = (context: GPUCanvasContext, device: GPUDevice) => {
 context.configure({device,format:'rgba16float',toneMapping:{mode:'extended'}});
 return context.getConfiguration?.()?.toneMapping?.mode==='extended';
};

let pending: Promise<void> | undefined;
let device: GPUDevice | undefined;
const listeners = new Set<()=>void>();
export function subscribeVisualizerHDR(change:()=>void) {
 listeners.add(change);
 return () => { listeners.delete(change); };
}
export function getVisualizerHDR() {
 return Boolean(device);
}
function disableHDR(failedDevice: GPUDevice) {
 if(device!==failedDevice)return;
 device=undefined;
 listeners.forEach(change=>change());
}
export function probeVisualizerHDR() {
 pending ??= (async()=>{
  try {
   const context=getContext(document.createElement('canvas'));
   if(!context)return;
   const adapter=await navigator.gpu?.requestAdapter();
   if(!adapter)return;
   const gpu=await adapter.requestDevice();
   const supported=configure(context,gpu);
   context.unconfigure();
   if(!supported){gpu.destroy();return;}
   device=gpu;
   listeners.forEach(change=>change());
   void gpu.lost.then(()=>disableHDR(gpu));
  }catch{
   // Keep the underlying SDR scene when the webview or adapter rejects HDR.
  }
 })();
}

export function VisualizerHDR() {
 const canvas=useRef<HTMLCanvasElement>(null);
 useEffect(()=>{
  const gpu=device;
  if(!gpu)return;
  let context: GPUCanvasContext | null=null;
  try{
   context=canvas.current&&getContext(canvas.current);
   if(context&&configure(context,gpu)){
    const encoder=gpu.createCommandEncoder();
    const view=context.getCurrentTexture().createView();
    encoder.beginRenderPass({colorAttachments:[{view,loadOp:'clear',storeOp:'store',clearValue:[1.6,1.39,1.16,1]}]}).end();
    gpu.queue.submit([encoder.finish()]);
    return ()=>context?.unconfigure();
   }
  }catch{
   // Keep the SDR scene if configuring or drawing the HDR overlay fails.
  }
  disableHDR(gpu);
  context?.unconfigure();
 },[]);
 return <canvas ref={canvas} width={4} height={4} className="visualizer-hdr-canvas" aria-hidden="true"/>;
}
