import type {Extension,ExtensionRequest,ExtensionResponse,MarketplaceListing} from './extensions/types';
import type {TranslationRequest,TranslationResponse} from './lyricTranslation';
const base={version:'1.0.0',author:'Fixture',main:'main.js',permissions:[],hosts:[],panel:false,translator:false,background:false,theme:'app'} as const;
const market:MarketplaceListing[]=[
 {...base,permissions:['playback','playback-control'],id:'sleep-timer',name:'Sleep Timer',description:'Pauses your music after a while.',icon:{name:'Song',color:'#2b2f6b'},panel:true,hosts:[]},
 {...base,permissions:[],id:'word-helper',name:'Word Helper',description:'Translates lyrics.',icon:{name:'TranslateML',color:'#1f9d7a'},translator:true,hosts:['api.example.com']},
];
let installed:Extension[]=[];
export function extensionFixture(request:ExtensionRequest):ExtensionResponse{
 if(request.action==='marketplace')return {marketplace:market};
 if(request.action==='install'){const item=market.find(value=>value.id===request.id)!;installed=[...installed,{...item,enabled:true,local:false,icon_image:null,needs_compile:false,revision:'1'}];}
 if(request.action==='enable')installed=installed.map(item=>item.id===request.id?{...item,enabled:!!request.enabled}:item);
 if(request.action==='remove')installed=installed.filter(item=>item.id!==request.id);
 return {extensions:installed};
}
export function translationFixture({lines=[]}:TranslationRequest):TranslationResponse{
 return {state:'ready',source:'es',lines:lines.map(line=>line.trim()?`Translated: ${line}`:''),message:null};
}
