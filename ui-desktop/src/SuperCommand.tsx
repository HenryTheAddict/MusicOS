import {useViewActive} from './ViewScope';
import {useEffect,useLayoutEffect,useMemo,useRef,useState,useId} from 'react';
import {Cover,Icon} from './components';
import {call,errorText} from './bridge';
import {trackCredits} from './credits';
import {extractHighlightTerms} from './findQuery';
import {commandScore,groupMusicResults,highlightParts} from './commandSearch';
import {searchLibrary,type Match} from './commandIndex';
import type {Album,Artist,Genre,Library,SavedCollection,SparkRecommendation} from './types';
const SCOPE_PAGE_SIZE=40;
interface Result {group:string;score:number;id:string;title:string;detail:string;icon?:string;cover?:string|null;disabled?:boolean;aliases?:string[];run:()=>void}
/** `title` also lists the command in ordinary search. `argument` turns text after the name ("volume 40") into an action. */
export interface SlashCommand {name:string;aliases?:string[];title?:string;keywords?:string[];description:string;icon:string;unavailable?:string;run:()=>void;argument?:(text:string)=>{title:string;run:()=>void}|null}
const recentKey='musicos-recent-commands';
function recentCommands():string[]{try{const value=JSON.parse(localStorage.getItem(recentKey)??'[]');return Array.isArray(value)?value.filter(id=>typeof id==='string').slice(0,4):[];}catch{return [];}}
function rememberCommand(id:string){try{localStorage.setItem(recentKey,JSON.stringify([id,...recentCommands().filter(old=>old!==id)].slice(0,4)));}catch{/* Recents are a convenience. */}}
const plural=(count:number,word:string)=>`${count} ${word}${count===1?'':'s'}`;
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
 const hasGenres=!!onGenre;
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
 const highlightTerms=useMemo(()=>extractHighlightTerms(query),[query]);
 const slashMode=query.trimStart().startsWith('/');
 const [recents,setRecents]=useState(recentCommands);
 const slashResults=useMemo<Result[]>(()=>{
  if(!slashMode)return [];
  const [needle='',...rest]=query.trim().slice(1).toLowerCase().split(/\s+/),text=rest.join(' ');
  return slashCommands.flatMap(command=>{
   const names=[command.name,...(command.aliases??[])];
   const filled=text&&command.argument&&names.includes(needle)?command.argument(text):null;
   const score=filled||names.some(name=>name.startsWith(needle))?0:text?null:commandScore(needle,command.title??command.name,command.keywords);
   if(score===null)return [];
   return [{group:'Slash commands',score,id:`slash-${command.name}`,title:`/${command.name}`,
    aliases:command.aliases?.map(alias=>`/${alias}`),icon:command.icon,disabled:!!command.unavailable,
    detail:command.unavailable?`${command.description} · ${command.unavailable}`:filled?.title??command.description,run:filled?.run??command.run}];
  }).sort((a,b)=>a.score-b.score);
 },[query,slashMode,slashCommands]);
 const needle=slashMode?'':query.trim();
 const music=useMemo(()=>slashMode?[]:searchLibrary(needle,library,collections,hasGenres),[needle,library,collections,hasGenres,slashMode]);
 function show(match:Match):Result{
  const {group,score,title,item}=match,go=handlers;
  switch(group){
   case 'Songs':return {group,score,title,id:`song-${item.id}`,detail:`${trackCredits(item).join(' + ')}${item.album?` · ${item.album}`:''}${item.available?'':' · Unavailable'}`,cover:item.cover_art_path,icon:'Song',disabled:!item.available,run:()=>go.current.onPlay(item.id)};
   case 'Albums':return {group,score,title,id:item.id,detail:`${item.artist.replaceAll(';',' +')}${item.year>0?` · ${item.year}`:''}`,cover:item.cover,icon:'Album',run:()=>go.current.onAlbum(item)};
   case 'Artists':return {group,score,title,id:item.id,detail:`${plural(item.album_ids.length,'album')} · ${plural(item.track_ids.length,'song')}`,cover:item.portrait,icon:'Artist',run:()=>go.current.onArtist(item)};
   case 'Genres':return {group,score,title,id:item.id,detail:`${plural(item.album_ids.length,'album')} · ${plural(item.track_ids.length,'song')}`,icon:'Genre',run:()=>go.current.onGenre?.(item)};
   case 'Collections':return {group,score,title,id:item.id,detail:`${item.kind==='audio'?'Sparklist':item.spark?'Smart playlist':'Playlist'} · ${item.track_ids.length} ${item.track_ids.length===1?'song':'songs'}`,icon:item.kind==='audio'?'Sparklist':'Playlist',run:()=>go.current.onCollection(item)};
  }
 }
 const commands=useMemo(()=>{
  if(slashMode||/\b(?:artist|album|genre|year|is):/i.test(needle))return [];
  type Action=Omit<Result,'group'|'score'>&{keywords?:string[]};
  const actions:Action[]=[...(hasTrack?[{id:'toggle',title:isPlaying?'Pause music':'Play music',detail:'Playback',keywords:['play','pause','resume','stop'],icon:isPlaying?'pause':'play',run:()=>handlers.current.onPlayback('toggle')},{id:'next',title:'Next song',detail:'Playback',keywords:['skip'],icon:'next',run:()=>handlers.current.onPlayback('next')},{id:'previous',title:'Previous song',detail:'Playback',keywords:['back','last song'],icon:'prev',run:()=>handlers.current.onPlayback('previous')}]:[]),{id:'new-playlist',title:'Create playlist',detail:'Your collection, your order',keywords:['new playlist'],icon:'Playlist',run:()=>{setCreating(true);setQuery('');setScope('All');setError('');}},{id:'queue',title:'Open Up next',detail:'Listening queue and DJmode',keywords:['queue'],icon:'queue',run:()=>handlers.current.onQueue()},{id:'collections',title:'Manage collections',detail:'Playlists, Sparklists, and Smart playlists',icon:'Playlist',run:()=>handlers.current.onNavigate('Playlists')},...['Home','Albums','Artists','Genres','Songs','Favorites','Settings','Devices'].map(title=>({id:`navigate-${title}`,title:`Go to ${title}`,detail:'Navigation',keywords:[title,`open ${title}`],icon:title==='Artists'?'Artist':title==='Settings'?'Settings':'Album',run:()=>handlers.current.onNavigate(title)}))];
  const [first,...rest]=needle.split(/\s+/),named=(command:SlashCommand)=>[command.name,...(command.aliases??[])].includes(first.toLowerCase());
  const titled:Action[]=slashCommands.flatMap(command=>{
   if(!command.title||command.unavailable)return [];
   const filled=rest.length&&command.argument&&named(command)?command.argument(rest.join(' ')):null;
   return [{id:`app-${command.name}`,title:filled?.title??command.title,detail:command.description,icon:command.icon,keywords:[...(command.keywords??[]),command.name,...(command.aliases??[]),...(filled?[needle]:[])],run:filled?.run??command.run}];
  });
  if(!needle){
   const all=[...actions,...titled],recent=recents.flatMap(id=>all.find(action=>action.id===id)??[]);
   return [...recent.map(action=>({...action,group:'Recent',score:0})),...actions.filter(action=>!recent.includes(action)).map(action=>({...action,group:'Commands',score:0}))] as Result[];
  }
  return [...actions,...titled].flatMap(action=>{const score=commandScore(needle,action.title,action.keywords);return score===null?[]:[{...action,group:'Commands',score}];}).sort((a,b)=>a.score-b.score) as Result[];
 },[needle,slashMode,slashCommands,isPlaying,hasTrack,recents]);
 const recommended=useMemo<Result[]>(()=>needle||slashMode?[]:recommendations.map(({item,reason})=>({group:'For your mood',score:0,id:`recommended-${item.id}`,title:item.name,detail:reason,icon:'Sparklist',run:()=>handlers.current.onCollection(item)})),[needle,slashMode,recommendations]);
 const counts=useMemo(()=>{const found=new Map<string,number>();for(const {group} of [...recommended,...music,...commands])found.set(group,(found.get(group)??0)+1);return found;},[recommended,music,commands]);
 const preview=useMemo(()=>{
  if(slashMode)return slashResults;
  const shown=new Map<string,number>(),top:Match[]=[];
  for(const match of music){const count=shown.get(match.group)??0;if(count<12&&!recommended.some(row=>row.id===`recommended-${match.item.id}`)){shown.set(match.group,count+1);top.push(match);}}
  const songs=groupMusicResults(top).map(show);
  // A command you clearly asked for goes first; otherwise music keeps the top spot.
  const ahead=needle.length>=2&&commands.length>0&&commands[0].score<=2&&commands[0].score<(songs[0]?.score??Infinity);
  const recent=needle?[]:commands.filter(row=>row.group==='Recent');
  return ahead?[...commands.slice(0,8),...songs]:[...recent,...recommended,...songs,...(needle?commands.slice(0,8):commands.slice(recent.length))];
 },[recommended,music,commands,slashMode,slashResults,needle]);
 const scopeGroups=useMemo(()=>{
  if(!query.trim()||slashMode)return [];
  const present=[...new Set(preview.map(r=>r.group))];
  return present.length>1||(counts.get(present[0])??0)>preview.length?present:[];
 },[query,preview,counts,slashMode]);
 const activeScope=scope!=='All'&&scopeGroups.includes(scope)?scope:'All';
 const scopedResults=useMemo(()=>activeScope==='All'?preview:activeScope==='Commands'?commands:music.filter(r=>r.group===activeScope),[preview,activeScope,music,commands]);
 const results=useMemo<Result[]>(()=>activeScope==='All'?scopedResults as Result[]:scopedResults.slice(0,visibleLimit).map(row=>'item' in row?show(row):row),[activeScope,scopedResults,visibleLimit]);
 const hasMore=results.length<scopedResults.length;
 useEffect(()=>{setActive(0);if(!query.trim())setScope('All');},[query]);
 useEffect(()=>setActive(0),[activeScope]);
 useEffect(()=>setVisibleLimit(SCOPE_PAGE_SIZE),[query,activeScope]);
 useEffect(()=>setActive(index=>Math.max(0,Math.min(index,results.length-1))),[results.length]);
 useEffect(()=>{if(open&&viewActive)resultList.current?.querySelector('[role="option"][aria-selected="true"]')?.scrollIntoView({block:'nearest'});},[active,results,open,viewActive]);
 function select(result:Result){if(!open)return;if(result.disabled){if(slashMode)input.current?.focus({preventScroll:true});return;}if(result.group==='Commands'||result.group==='Recent'){rememberCommand(result.id);setRecents(recentCommands());}result.run();if(result.id!=='new-playlist'&&presentation==='dialog')onClose();}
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
