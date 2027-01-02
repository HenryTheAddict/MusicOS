export const visualizerDevice = () => device;
export const getContext = (canvas: HTMLCanvasElement) => canvas.getContext('webgpu') as GPUCanvasContext | null;
export const configure = (context: GPUCanvasContext, device: GPUDevice) => {
 context.configure({device,format:'rgba16float',toneMapping:{mode:'extended'},alphaMode:'premultiplied'});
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
export function disableHDR(failedDevice: GPUDevice) {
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
