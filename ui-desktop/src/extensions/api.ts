import {call} from '../bridge';
import {solidAssetIcon} from '../AssetIcon';
import {clockPosition,currentPlaybackClock} from '../playbackFeed';
import {lyricCall} from '../lyrics';
import type {Library,Playback,PlaybackAction,Track} from '../types';
import type {ExtensionManifest,ExtensionPermission} from './types';

export type ExtensionContext={library:Library;player:Playback;run:(action:PlaybackAction)=>Promise<unknown>;toast:(text:string)=>void;close:()=>void};
/** What extensions see of a song. File locations stay private. */
export function publicSong(track:Track){
 return {id:track.id,title:track.title,artist:track.artist,album:track.album,albumArtist:track.album_artist??null,genre:track.genre,year:track.year,duration:track.duration,trackNumber:track.track_number,discNumber:track.disc_number,favorite:track.favorited,available:track.available};
}
export function publicPlayback(player:Playback){
 const clock=currentPlaybackClock(),current=clock.trackId===player.track?.id;
 return {song:player.track?publicSong(player.track):null,playing:player.is_playing,position:current?clockPosition(clock):player.position,speed:current?clock.speed:1};
}
const needs:Record<string,ExtensionPermission|null>={
 'playback.get':'playback','playback.artwork':'playback',
 'playback.play':'playback-control','playback.pause':'playback-control','playback.next':'playback-control','playback.previous':'playback-control','playback.seek':'playback-control','playback.playSongs':'playback-control','playback.queue':'playback-control',
 'library.search':'library','library.songs':'library','lyrics.get':'lyrics',
 'storage.get':null,'storage.set':null,'ui.toast':null,'ui.close':null,'ui.icon':null,
};
const whole=(value:unknown,low:number,high:number,fallback:number)=>typeof value==='number'&&Number.isFinite(value)?Math.max(low,Math.min(high,Math.floor(value))):fallback;
const stores=new Map<string,Promise<Record<string,unknown>>>();
const saves=new Map<string,Promise<unknown>>();
export function forgetExtensionStorage(id:string){stores.delete(id);saves.delete(id);}
function storage(id:string){
 let values=stores.get(id);
 if(!values){values=call('extensions',{request:{action:'storage_read',id}}).then(result=>result.values??{});values.catch(()=>stores.delete(id));stores.set(id,values);}
 return values;
}
async function artwork(track:Track|null|undefined){
 if(!track)return null;
 const path=track.cover_art_path??await call('library_artwork',{trackId:track.id});
 return path?call('extension_artwork',{path}):null;
}
export async function answerExtension(manifest:Pick<ExtensionManifest,'id'|'permissions'>,method:string,args:unknown[],context:ExtensionContext):Promise<unknown>{
 if(!Object.hasOwn(needs,method))throw Error(`musicOS has no “${method}”.`);
 const permission=needs[method];
 if(permission&&!manifest.permissions.includes(permission))throw Error(`Add "${permission}" to permissions in manifest.json to use ${method}.`);
 const {library,player,run}=context,[first,second]=args;
 const known=(id:unknown)=>{const track=library.tracks.find(item=>item.id===id);if(!track)throw Error('That song is not in the library.');return track;};
 switch(method){
  case 'playback.get':return publicPlayback(player);
  case 'playback.artwork':return artwork(player.track);
  case 'playback.play':if(!player.is_playing&&player.track)await run({type:'toggle'});return;
  case 'playback.pause':if(player.is_playing)await run({type:'toggle'});return;
  case 'playback.next':await run({type:'next'});return;
  case 'playback.previous':await run({type:'previous'});return;
  case 'playback.seek':if(typeof first!=='number'||!Number.isFinite(first))throw Error('seek needs a number of seconds.');await run({type:'seek',position:Math.max(0,first)});return;
  case 'playback.playSongs':{
   if(!Array.isArray(first)||!first.length||first.length>5000)throw Error('playSongs needs a list of song ids.');
   const available=new Set(library.tracks.filter(track=>track.available).map(track=>track.id));
   if(!first.every(id=>available.has(id)))throw Error('One of those songs is unavailable.');
   await run({type:'play',ids:first,start_index:whole(second,0,first.length-1,0),shuffle:false});return;
  }
  case 'playback.queue':await run({type:'add_to_queue',id:known(first).id});return;
  case 'library.search':{
   const words=String(first??'').toLowerCase().split(/\s+/).filter(Boolean),limit=whole(second,1,500,50),found:ReturnType<typeof publicSong>[]=[];
   for(const track of library.tracks){
    const text=`${track.title} ${track.artist} ${track.album} ${track.genre}`.toLowerCase();
    if(words.every(word=>text.includes(word)))found.push(publicSong(track));
    if(found.length>=limit)break;
   }
   return found;
  }
  case 'library.songs':{const offset=whole(first,0,library.tracks.length,0);return {total:library.tracks.length,albums:library.albums.length,songs:library.tracks.slice(offset,offset+whole(second,1,1000,200)).map(publicSong)};}
  case 'lyrics.get':{
   if(!player.track)return null;
   const doc=(await lyricCall({action:'load',trackId:player.track.id})).document;
   if(!doc)return null;
   const offset=doc.metadata.offset_ms;
   return {instrumental:doc.metadata.instrumental,plain:doc.plain,lines:doc.lines.map(line=>({text:line.text,start:(line.start_ms+offset)/1000,end:line.end_ms===undefined?null:(line.end_ms+offset)/1000}))};
  }
  case 'storage.get':return (await storage(manifest.id))[String(first)]??null;
  case 'storage.set':{
   const values=await storage(manifest.id),key=String(first);
   if(key.length>200)throw Error('Storage names can have up to 200 characters.');
   // Everyone shares this object, so saves made together keep each other's values.
   if(second===null||second===undefined)delete values[key];else values[key]=second;
   const save=(saves.get(manifest.id)??Promise.resolve()).catch(()=>{}).then(async()=>call('extensions',{request:{action:'storage_write',id:manifest.id,values:{...values}}}));
   saves.set(manifest.id,save);await save;return;
  }
  case 'ui.toast':context.toast(String(first??'').slice(0,160));return;
  case 'ui.close':context.close();return;
  case 'ui.icon':return solidAssetIcon(String(first));
 }
}
