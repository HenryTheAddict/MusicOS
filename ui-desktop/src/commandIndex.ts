import {albumLossless} from './albumQuality';
import {compileListFind,fold,foldRecord,includesUnavailableSongs,type FindRecord} from './findQuery';
import {foldedScore} from './commandSearch';
import type {Album,Artist,Genre,Library,SavedCollection,Track} from './types';

export type Match=
 |{group:'Songs';score:number;title:string;item:Track}
 |{group:'Albums';score:number;title:string;item:Album}
 |{group:'Artists';score:number;title:string;item:Artist}
 |{group:'Genres';score:number;title:string;item:Genre}
 |{group:'Collections';score:number;title:string;item:SavedCollection};
type Entry<T>={item:T;title:string;record:FindRecord};
const compare=new Intl.Collator().compare;

/* Folding accents and sorting titles cost far more than matching them. Both are
   kept per object, so a favorite or a new song only prepares what changed. */
const entries=new WeakMap<object,Entry<unknown>>(),lists=new WeakMap<object,Entry<unknown>[]>();
function prepare<T extends object>(items:T[],title:(item:T)=>string,record:(item:T)=>FindRecord):Entry<T>[]{
 const known=lists.get(items);if(known)return known as Entry<T>[];
 const list=items.map(item=>{
  let entry=entries.get(item) as Entry<T>|undefined;
  if(!entry){const value=record(item);entry={item,title:title(item),record:{...value,folded:foldRecord(value)}};entries.set(item,entry);}
  return entry;
 }).sort((a,b)=>compare(a.title,b.title));
 lists.set(items,list);return list;
}
const songs=(library:Library)=>prepare(library.tracks,t=>t.title,t=>({title:t.title,artist:t.artist,album:t.album,genre:t.genre,year:t.year,favorited:t.favorited,available:t.available,lossless:t.audio_quality?.lossless}));
const albums=(library:Library)=>prepare(library.albums,a=>a.title,a=>({title:a.title,album:a.title,artist:a.artist,genre:a.genre,year:a.year}));
const artists=(library:Library)=>prepare(library.artists,a=>a.name,a=>({title:a.name,artist:a.name}));
const genres=(library:Library)=>prepare(library.genres,g=>g.name,g=>({title:g.name,genre:g.name}));
const saved=(collections:SavedCollection[])=>prepare(collections,c=>c.name,c=>({title:c.name,text:c.description??''}));

/** Prepare the library while the app is idle, so the first search is as quick as the rest. */
export function warmSearch(library:Library,collections:SavedCollection[]){songs(library);albums(library);artists(library);genres(library);saved(collections);}

/** Every match, best first within its group. Entries are already in title order, so scoring only buckets them. */
export function searchLibrary(query:string,library:Library,collections:SavedCollection[],withGenres:boolean):Match[]{
 // Only look for misspellings when nothing matches as typed.
 const exact=collectMatches(query,library,collections,withGenres,false);
 return exact.length||query.length<4?exact:collectMatches(query,library,collections,withGenres,true);
}
function collectMatches(query:string,library:Library,collections:SavedCollection[],withGenres:boolean,typos:boolean):Match[]{
 const needle=fold(query),matches=compileListFind(query,typos),unavailable=includesUnavailableSongs(query),flags=/\bis:/i.test(query);
 const found:Match[]=[];
 const collect=<T,>(group:Match['group'],list:Entry<T>[],accept:(entry:Entry<T>)=>boolean)=>{
  const buckets:Match[][]=[[],[],[],[],[],[]];
  for(const entry of list)if(accept(entry)){const score=foldedScore(needle,entry.record.folded!.title);buckets[score].push({group,score,title:entry.title,item:entry.item} as Match);}
  for(const bucket of buckets)for(const match of bucket)found.push(match);
 };
 if(query){
  collect('Songs',songs(library),({item,record})=>(item.available||unavailable)&&matches(record));
  const byId=flags?new Map(library.tracks.map(t=>[t.id,t])):undefined;
  collect('Albums',albums(library),({item,record})=>{
   if(!byId)return matches(record);
   const tracks=item.track_ids.flatMap(id=>byId.get(id)??[]);
   return matches({...record,favorited:tracks.some(t=>t.favorited),available:tracks.some(t=>t.available),lossless:albumLossless(tracks)});
  });
  collect('Artists',artists(library),({record})=>matches(record));
  if(withGenres)collect('Genres',genres(library),({record})=>matches(record));
 }
 collect('Collections',saved(collections),({record})=>matches(record));
 return found;
}
