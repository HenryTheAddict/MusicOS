import {useViewActive} from './ViewScope';
import {useEffect,useLayoutEffect,useMemo,useRef,useState,useId} from 'react';
import {Cover,Icon} from './components';
import {call,errorText} from './bridge';
import {trackCredits} from './credits';
import {albumLossless} from './albumQuality';
import {compileListFind,extractHighlightTerms,fold,includesUnavailableSongs} from './findQuery';
import {searchScore,groupMusicResults,highlightParts,rankMusicResults} from './commandSearch';
import type {Album,Artist,Genre,Library,SavedCollection,SparkRecommendation} from './types';
const SCOPE_PAGE_SIZE=40;
interface Result {group:string;score:number;id:string;title:string;detail:string;icon?:string;cover?:string|null;disabled?:boolean;aliases?:string[];run:()=>void}
export interface SlashCommand {name:string;aliases?:string[];description:string;icon:string;unavailable?:string;run:()=>void}
function Highlight({text,terms}:{text:string;terms:string[]}){
 const parts=highlightParts(text,terms);
 return <>{parts.map((part,i)=>part.match?<mark key={i}>{part.text}</mark>:part.text)}</>;
}
export default function SuperCommand({presentation='dialog',focusRequest=0,open,library,collections,recommendations,isPlaying,hasTrack,slashCommands,onClose,onPlay,onAlbum,onArtist,onGenre,onCollection,onNavigate,onPlayback,onQueue,onCreate}:{presentation?:'dialog'|'page';focusRequest?:number;open:boolean;library:Library;collections:SavedCollection[];recommendations:(SparkRecommendation&{item:SavedCollection})[];isPlaying:boolean;hasTrack:boolean;slashCommands:SlashCommand[];onClose:()=>void;onPlay:(id:number)=>void;onAlbum:(album:Album)=>void;onArtist:(artist:Artist)=>void;onGenre?:(genre:Genre)=>void;onCollection:(item:SavedCollection)=>void;onNavigate:(destination:string)=>void;onPlayback:(action:'toggle'|'next'|'previous')=>void;onQueue:()=>void;onCreate:(items:SavedCollection[])=>void}){
 const dialog=useRef<HTMLDialogElement>(null),resultList=useRef<HTMLDivElement>(null),input=useRef<HTMLInputElement>(null);
 const viewActive=useViewActive(),prefix=useId().replace(/[^a-zA-Z0-9]/g,'');
 const resultsId=`${prefix}-command-results`;
 const resultId=(index:number)=>`${prefix}-command-${index}`;
 const transition=useRef<Animation|null>(null);
 const handlers=useRef({onPlay,onAlbum,onArtist,onGenre,onCollection,onNavigate,onPlayback,onQueue});handlers.current={onPlay,onAlbum,onArtist,onGenre,onCollection,onNavigate,onPlayback,onQueue};
 const [query,setQuery]=useState(''),[scope,setScope]=useState<string>('All'),[active,setActive]=useState(0),[creating,setCreating]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const [visibleLimit,setVisibleLimit]=useState(SCOPE_PAGE_SIZE);
 useEffect(()=>{if(presentation!=='dialog')return;const opener=document.activeElement as HTMLElement|null;const modal=dialog.current;modal?.showModal();input.current?.focus();return()=>{modal?.close();if(opener?.isConnected)opener.focus({preventScroll:true});};},[presentation]);
 useEffect(()=>{if(open&&viewActive&&presentation==='page')input.current?.focus({preventScroll:true});},[open,viewActive,presentation,focusRequest]);
 useLayoutEffect(()=>{
  const node=dialog.current;if(!node)return;
  const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches;
  const current=getComputedStyle(node);
  const from={opacity:transition.current?current.opacity:open?'0':'1',transform:transition.current?current.transform:open?'translateY(-8px) scale(.985)':'none'};
  transition.current?.cancel();
  const to={opacity:open?'1':'0',transform:open?'none':'translateY(-8px) scale(.985)'};
  node.style.opacity=to.opacity;node.style.transform=reduced?'none':to.transform;
  if(!reduced){const animation=node.animate([from,to],{duration:180,easing:'ease-out'});animation.id='command-presence';transition.current=animation;}
  return()=>{const current=getComputedStyle(node);node.style.opacity=current.opacity;node.style.transform=current.transform;transition.current?.cancel();};
 },[open]);
 useEffect(()=>()=>transition.current?.cancel(),[]);
 const tracksById=useMemo(()=>new Map(library.tracks.map(t=>[t.id,t])),[library.tracks]);
 const highlightTerms=useMemo(()=>extractHighlightTerms(query),[query]);
 const slashMode=query.trimStart().startsWith('/');
 const slashResults=useMemo<Result[]>(()=>{
  if(!slashMode)return [];
  const needle=query.trim().slice(1).toLowerCase();
  return slashCommands.filter(command=>[command.name,...(command.aliases??[])].some(name=>name.startsWith(needle))).map(command=>({
   group:'Slash commands',score:0,id:`slash-${command.name}`,title:`/${command.name}`,
   aliases:command.aliases?.map(alias=>`/${alias}`),icon:command.icon,disabled:!!command.unavailable,
   detail:command.unavailable?`${command.description} · ${command.unavailable}`:command.description,run:command.run,
  }));
 },[query,slashMode,slashCommands]);
 const {recommended,music,commands,counts}=useMemo(()=>{
   if(slashMode)return {recommended:[],music:[],commands:[],counts:new Map<string,number>()};
   const needle=query.trim();
   const foldedNeedle=fold(needle);
   const needleWords=foldedNeedle?foldedNeedle.split(' '):[];
   const hasMusicFilter=/\b(?:artist|album|genre|year|is):/i.test(needle);
   const findMatch=compileListFind(needle);
   const includeUnavailable=includesUnavailableSongs(needle);
   const matchCommand=(text:string)=>!needle||(!hasMusicFilter&&needleWords.every(word=>fold(text).includes(word)));
   const actions:Omit<Result,'group'|'score'>[]=[...(hasTrack?[{id:'toggle',title:isPlaying?'Pause music':'Play music',detail:'Playback',icon:isPlaying?'pause':'play',run:()=>handlers.current.onPlayback('toggle')},{id:'next',title:'Next song',detail:'Playback',icon:'next',run:()=>handlers.current.onPlayback('next')},{id:'previous',title:'Previous song',detail:'Playback',icon:'prev',run:()=>handlers.current.onPlayback('previous')}]:[]),{id:'new-playlist',title:'Create playlist',detail:'Your collection, your order',icon:'Playlist',run:()=>{setCreating(true);setQuery('');setScope('All');setError('');}},{id:'queue',title:'Open Up next',detail:'Listening queue and DJmode',icon:'queue',run:()=>handlers.current.onQueue()},{id:'collections',title:'Manage collections',detail:'Playlists, Sparklists, and Smart playlists',icon:'Playlist',run:()=>handlers.current.onNavigate('Playlists')},...['Home','Albums','Artists','Genres','Songs','Favorites','Settings','Devices'].map(title=>({id:`navigate-${title}`,title:`Go to ${title}`,detail:'Navigation',icon:title==='Artists'?'Artist':'Album',run:()=>handlers.current.onNavigate(title)}))];
   const commands=actions.filter(r=>matchCommand(`${r.title} ${r.detail}`)).map(r=>({...r,group:'Commands',score:searchScore(needle,r.title)}));
   const found:Result[]=[];
   if(needle){
     found.push(...library.tracks.filter(t=>(t.available||includeUnavailable)&&findMatch({title:t.title,artist:t.artist,album:t.album,genre:t.genre,year:t.year,favorited:t.favorited,available:t.available,lossless:t.audio_quality?.lossless})).map(t=>({group:'Songs',score:searchScore(needle,t.title),id:`song-${t.id}`,title:t.title,detail:`${trackCredits(t).join(' + ')}${t.album?` · ${t.album}`:''}${t.available?'':' · Unavailable'}`,cover:t.cover_art_path,icon:'Song',disabled:!t.available,run:()=>handlers.current.onPlay(t.id)})));
     found.push(...library.albums.filter(a=>{const songs=a.track_ids.map(id=>tracksById.get(id)).filter(t=>!!t);return findMatch({title:a.title,album:a.title,artist:a.artist,genre:a.genre,year:a.year,favorited:songs.some(t=>t.favorited),available:songs.some(t=>t.available),lossless:albumLossless(songs)});}).map(a=>({group:'Albums',score:searchScore(needle,a.title),id:a.id,title:a.title,detail:`${a.artist.replaceAll(';',' +')}${a.year>0?` · ${a.year}`:''}`,cover:a.cover,icon:'Album',run:()=>handlers.current.onAlbum(a)})));
     found.push(...library.artists.filter(a=>findMatch({title:a.name,artist:a.name})).map(a=>({group:'Artists',score:searchScore(needle,a.name),id:a.id,title:a.name,detail:`${a.album_ids.length} album${a.album_ids.length===1?'':'s'} · ${a.track_ids.length} song${a.track_ids.length===1?'':'s'}`,cover:a.portrait,icon:'Artist',run:()=>handlers.current.onArtist(a)})));
     if(handlers.current.onGenre){
       found.push(...library.genres.filter(g=>findMatch({title:g.name,genre:g.name})).map(g=>({group:'Genres',score:searchScore(needle,g.name),id:g.id,title:g.name,detail:`${g.album_ids.length} album${g.album_ids.length===1?'':'s'} · ${g.track_ids.length} song${g.track_ids.length===1?'':'s'}`,icon:'Genre',run:()=>handlers.current.onGenre?.(g)})));
     }
   }
   found.push(...collections.filter(c=>findMatch({title:c.name,text:c.description??''})).map(c=>({group:'Collections',score:searchScore(needle,c.name),id:c.id,title:c.name,detail:`${c.kind==='audio'?'Sparklist':c.spark?'Smart playlist':'Playlist'} · ${c.track_ids.length} songs`,icon:c.kind==='audio'?'Sparklist':'Playlist',run:()=>handlers.current.onCollection(c)})));
   const recommended:Result[]=!needle?recommendations.map(({item,reason})=>({group:'For your mood',score:0,id:`recommended-${item.id}`,title:item.name,detail:reason,icon:'Sparklist',run:()=>handlers.current.onCollection(item)})):[];
   const music=found.filter(row=>!recommended.some(r=>r.id===`recommended-${row.id}`));
   const groupCounts=new Map<string,number>();
   for(const item of [...recommended,...music,...commands])groupCounts.set(item.group,(groupCounts.get(item.group)??0)+1);
   return {recommended,music,commands,counts:groupCounts};
 },[query,library,tracksById,collections,recommendations,isPlaying,hasTrack,slashMode]);
 const preview=useMemo(()=>slashMode?slashResults:[...recommended,...groupMusicResults(music),...commands],[recommended,music,commands,slashMode,slashResults]);
 const scopeGroups=useMemo(()=>{
  if(!query.trim()||slashMode)return [];
  const present=[...new Set(preview.map(r=>r.group))];
  return present.length>1||(counts.get(present[0])??0)>preview.length?present:[];
 },[query,preview,counts,slashMode]);
 const activeScope=scope!=='All'&&scopeGroups.includes(scope)?scope:'All';
 const scopedResults=useMemo(()=>activeScope==='All'?preview:activeScope==='Commands'?commands:rankMusicResults(music.filter(r=>r.group===activeScope)),[preview,activeScope,music,commands]);
 const results=useMemo(()=>activeScope==='All'?scopedResults:scopedResults.slice(0,visibleLimit),[activeScope,scopedResults,visibleLimit]);
 const hasMore=results.length<scopedResults.length;
 useEffect(()=>{setActive(0);if(!query.trim())setScope('All');},[query]);
 useEffect(()=>setActive(0),[activeScope]);
 useEffect(()=>setVisibleLimit(SCOPE_PAGE_SIZE),[query,activeScope]);
 useEffect(()=>setActive(index=>Math.max(0,Math.min(index,results.length-1))),[results.length]);
 useEffect(()=>{if(open&&viewActive)resultList.current?.querySelector('[role="option"][aria-selected="true"]')?.scrollIntoView({block:'nearest'});},[active,results,open,viewActive]);
 function select(result:Result){if(!open)return;if(result.disabled){if(slashMode)input.current?.focus({preventScroll:true});return;}result.run();if(result.id!=='new-playlist'&&presentation==='dialog')onClose();}
 function showMore(){setActive(results.length);setVisibleLimit(limit=>limit+SCOPE_PAGE_SIZE);input.current?.focus({preventScroll:true});}
 async function create(){if(busy)return;setBusy(true);setError('');try{onCreate(await call('collections',{request:{action:'create',name:query}}));if(presentation==='dialog')onClose();else setCreating(false);}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 const body=<><header><Icon name="search"/><input ref={input} role="combobox" aria-label={creating?'Playlist name':'SuperCommand search'} aria-expanded={!creating} aria-controls={resultsId} aria-activedescendant={!creating&&results[active]?resultId(active):undefined} placeholder={creating?'Name your playlist…':'Search music or type / for commands…'} value={query} onChange={e=>setQuery(e.target.value)}/>{!creating&&query&&<button type="button" className="command-clear" aria-label="Clear search" onClick={()=>{setQuery('');setScope('All');input.current?.focus();}}><Icon name="tinyX"/></button>}<button aria-label="Close SuperCommand" onClick={onClose}>Esc</button></header>
 {!creating&&scopeGroups.length>0&&<div className="command-scopes" role="tablist" aria-label="Filter search results">
  <button type="button" role="tab" aria-selected={activeScope==='All'} className="command-scope" onClick={()=>{setScope('All');input.current?.focus();}}>All</button>
  {scopeGroups.map(group=><button key={group} type="button" role="tab" aria-selected={activeScope===group} className="command-scope" onClick={()=>{setScope(group);input.current?.focus();}}><span>{group}</span><small>{counts.get(group)??0}</small></button>)}
 </div>}
 {creating?<section className="command-create"><h2>Create playlist</h2><p>It will appear in your stuff.</p><button className="primary" disabled={busy||!query.trim()} onClick={()=>void create()}>{busy?'Creating…':'Create playlist'}</button>{error&&<p role="alert">{error}</p>}<button onClick={()=>{setCreating(false);setQuery('');}}>Back to commands</button></section>:<div ref={resultList} id={resultsId} className="command-results" role="listbox" aria-label={slashMode?'Slash commands':'Commands and music'}>
  {[...new Set(results.map(result=>result.group))].map(group=><section className={slashMode?'command-group command-slash':'command-group'} key={group} role="group" aria-label={group}><h3 aria-hidden="true">{group}</h3>{results.map((result,index)=>result.group===group&&<button key={result.id} id={resultId(index)} role="option" tabIndex={-1} aria-disabled={result.disabled||undefined} aria-selected={active===index} onMouseMove={()=>setActive(index)} onClick={()=>select(result)}>
   {result.cover?<Cover src={result.cover} title={result.title}/>:<Icon name={result.icon??'search'} motion={!slashMode}/>}
   <span>{slashMode?<span className="command-slash-name"><strong><Highlight text={result.title} terms={highlightTerms}/></strong>{result.aliases?.map(alias=><span key={alias} className="command-alias"><Highlight text={alias} terms={highlightTerms}/></span>)}</span>:<strong><Highlight text={result.title} terms={highlightTerms}/></strong>}<small>{slashMode?result.detail:<Highlight text={result.detail} terms={highlightTerms}/>}</small></span>
   {!result.disabled&&<kbd aria-hidden={slashMode||undefined}>↵</kbd>}
  </button>)}</section>)}
  {!results.length&&<p className="command-empty">{slashMode?<>No commands match. Type <code>/</code> to see all commands.</>:<>No matches. Try an artist, album, song, <code>is:favorite</code>, or command.</>}</p>}
 </div>}
 <footer><strong>{hasMore?`Showing ${results.length} of ${scopedResults.length} results`:query.trim()?`${results.length} ${results.length===1?'result':'results'}`:'Search musicOS'}</strong>{hasMore&&<button type="button" className="command-scope" onClick={showMore}>Show more results</button>}<span>↑↓ Move · ↵ Select · Esc {presentation==='page'?'Back':'Close'}</span></footer></>;
 const keys=(e:React.KeyboardEvent)=>{if(!open||!viewActive)return;if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();setActive(index=>Math.max(0,Math.min(results.length-1,index+(e.key==='ArrowDown'?1:-1))));}if(e.key==='Enter'&&e.target===input.current&&!e.nativeEvent.isComposing){e.preventDefault();if(creating)void create();else if(results[active])select(results[active]);}if(e.key==='Escape'&&presentation==='page'&&!document.querySelector('[role=menu]:not([inert])')){e.preventDefault();onClose();}};
 if(presentation==='page')return <section className="supercommand command-page" aria-label="Search musicOS" aria-busy={busy} onKeyDown={keys}>{body}</section>;
 return <dialog ref={dialog} className="supercommand" data-open={open} aria-busy={busy} aria-label="SuperCommand" onCancel={e=>{e.preventDefault();onClose();}} onClick={e=>{if(e.target===e.currentTarget)onClose();}} onKeyDown={keys}>{body}</dialog>;
}
