import {useEffect,useMemo,useRef,useState} from 'react';
import {call,errorText} from './bridge';
import {translateWithExtension} from './extensions/store';
import type {LyricDocument} from './lyrics';
import type {Preferences} from './types';

export type LyricTranslation={enabled:boolean;language:string;provider:string};
export type TranslationRequest={action:'translate'|'store'|'open_languages';lines?:string[];target?:string;provider?:string;translated?:string[]};
export type TranslationResponse={state:string;source:string|null;lines:string[];message:string|null};
export const defaultTranslation:LyricTranslation={enabled:false,language:'',provider:'system'};
export const translationLanguages=['ar','zh-Hans','zh-Hant','nl','en','fr','de','hi','id','it','ja','ko','pl','pt','ru','es','th','tr','uk','vi'];
export function languageName(tag:string){try{return new Intl.DisplayNames(undefined,{type:'language'}).of(tag)??tag;}catch{return tag;}}
/** The computer's language, narrowed to one that can be translated into. */
export function systemLanguage(tag=navigator.language){
 if(/^zh/i.test(tag))return /hant|tw|hk|mo/i.test(tag)?'zh-Hant':'zh-Hans';
 const base=tag.split('-')[0].toLowerCase();
 return translationLanguages.includes(base)?base:'en';
}
export function translationSettings(preferences:Pick<Preferences,'lyric_translation'>|undefined){return {...defaultTranslation,...preferences?.lyric_translation};}

const cache=new Map<string,Promise<TranslationResponse>>(),maxCached=40;
export function clearTranslations(){cache.clear();}
async function translate(lines:string[],target:string,provider:string):Promise<TranslationResponse>{
 const first=await call('lyric_translation',{request:{action:'translate',lines,target,provider}});
 if(first.state!=='ask_extension')return first;
 const translated=await translateWithExtension(provider,first.lines,target);
 return call('lyric_translation',{request:{action:'store',lines,target,provider,translated}});
}
export function requestTranslation(lines:string[],target:string,provider:string){
 const key=JSON.stringify([provider,target,lines]);
 let job=cache.get(key);
 if(!job){
  job=translate(lines,target,provider);cache.set(key,job);
  // Only finished translations are remembered, so installing a language or
  // reconnecting works the next time the song is shown.
  job.then(result=>{if(!['ready','same_language','nothing_to_translate'].includes(result.state))cache.delete(key);},()=>cache.delete(key));
  while(cache.size>maxCached)cache.delete(cache.keys().next().value!);
 }
 return job;
}
export function translationProblem(result:TranslationResponse,target:string){
 const from=result.source?languageName(result.source):'this language',to=languageName(target);
 switch(result.state){
  case 'needs_language':return `Download ${from} and ${to} in Translation Languages to translate this song.`;
  case 'unsupported':return `Your Mac can’t translate ${from} to ${to}.`;
  case 'unavailable':return 'Add a translator from Settings → Extensions to translate lyrics on this computer.';
  case 'failed':return result.message??'This song couldn’t be translated.';
 }
 return '';
}
export type ShownTranslation={lines:string[];problem:string;needsLanguage:boolean;busy:boolean;language:string};
const nothing:ShownTranslation={lines:[],problem:'',needsLanguage:false,busy:false,language:''};
export function useLyricTranslation(doc:LyricDocument|null|undefined,active:boolean,settings:LyricTranslation):ShownTranslation{
 const {enabled,provider}=settings,target=settings.language||systemLanguage();
 const lines=useMemo(()=>!doc||doc.metadata.instrumental?[]:doc.lines.length?doc.lines.map(line=>line.text):doc.plain.split('\n'),[doc]);
 const [state,setState]=useState<ShownTranslation&{of?:string[]}>(nothing),run=useRef(0);
 useEffect(()=>{
  const token=++run.current;
  if(!enabled||!lines.some(line=>line.trim())){setState(nothing);return;}
  if(!active)return;
  setState(old=>old.of===lines&&old.language===target?old:{...nothing,busy:true});
  requestTranslation(lines,target,provider).then(
   result=>{if(token===run.current)setState({lines:result.state==='ready'?result.lines:[],problem:translationProblem(result,target),needsLanguage:result.state==='needs_language',busy:false,language:target,of:lines});},
   reason=>{if(token===run.current)setState({...nothing,problem:errorText(reason),of:lines});});
  return()=>{run.current++;};
 },[lines,active,enabled,target,provider]);
 return state.of===lines||state.busy?state:nothing;
}
