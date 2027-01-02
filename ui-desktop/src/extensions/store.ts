import {useSyncExternalStore} from 'react';
import {call,errorText} from '../bridge';
import type {Extension,ExtensionRequest,MarketplaceListing} from './types';

let installed:Extension[]=[],loaded=false,open:string|null=null;
const listeners=new Set<()=>void>();
const publish=()=>listeners.forEach(listener=>listener());
const subscribe=(listener:()=>void)=>{listeners.add(listener);return()=>{listeners.delete(listener);};};

export async function extensionAction(request:ExtensionRequest){
 const result=await call('extensions',{request});
 if(result.extensions){
  // The whole app reads this list, so an identical answer must not redraw it.
  if(JSON.stringify(result.extensions)!==JSON.stringify(installed))installed=result.extensions;
  loaded=true;
  if(open&&!installed.some(item=>item.id===open&&item.enabled))open=null;
  publish();
 }
 return result;
}
export async function loadMarketplace():Promise<MarketplaceListing[]>{return (await call('extensions',{request:{action:'marketplace'}})).marketplace??[];}
export function loadExtensions(){return extensionAction({action:'list'}).catch(error=>{console.warn('Extensions could not load:',errorText(error));});}
export function useExtensions(){return useSyncExternalStore(subscribe,()=>installed);}
export function useExtensionsLoaded(){return useSyncExternalStore(subscribe,()=>loaded);}
export function currentExtensions(){return installed;}
export function useOpenExtension(){return useSyncExternalStore(subscribe,()=>open);}
export function openExtensionId(){return open;}
export function openExtension(id:string|null){open=id;publish();}

/** TypeScript loses its types here, once per install, so authors need no build step. */
export async function prepareExtension(item:Extension):Promise<Extension>{
 if(!item.needs_compile)return item;
 const [{source},{transform}]=await Promise.all([call('extensions',{request:{action:'source',id:item.id}}),import('sucrase')]);
 const code=transform(source??'',{transforms:['typescript'],disableESTransforms:true,filePath:item.main}).code;
 const next=await extensionAction({action:'compiled',id:item.id,code});
 return next.extensions?.find(value=>value.id===item.id)??item;
}

type Translate=(lines:string[],target:string)=>Promise<string[]>;
let runTranslator:((id:string,...args:Parameters<Translate>)=>Promise<string[]>)|null=null;
/** The host owns the frames, so it answers translation requests from the lyrics view. */
export function setTranslatorRunner(runner:typeof runTranslator){runTranslator=runner;}
export function translateWithExtension(id:string,lines:string[],target:string){
 if(!runTranslator)return Promise.reject(Error('Extensions are still starting. Try again in a moment.'));
 return runTranslator(id,lines,target);
}
