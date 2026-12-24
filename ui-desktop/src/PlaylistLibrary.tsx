import {PreviewButton} from './SongPreview';
import './sparklistPolish.css';
import {haptic} from './haptics';
import {displayData} from './displayData';
import {TrackSelection} from './TrackSelection';
import SongSelector from './SongSelector';
import {songDragFeedback,startSongDrag,type SongDrag} from './songDrag';
import {useEffect,useLayoutEffect} from 'react';
import SparkLength from './SparkLength';
import {SmartEditor} from './SmartEditor';
import {useCollectionTone} from './collectionTone';
import {collectionCover,CoverChoice} from './CollectionDesign';
import {memo,useState,useRef,useMemo,type ReactNode} from 'react';
import {useVirtualizer} from '@tanstack/react-virtual';
import {open,save} from '@tauri-apps/plugin-dialog';
import {call,errorText,native} from './bridge';
import {Cover,Icon,Overflow,duration,collectionDuration} from './components';
import type {Library,SavedCollection,CollectionRequest,Track,SparkState} from './types';
type Shared={finding?:boolean;audioModel?:SparkState;library:Library;items:SavedCollection[];onChange:(items:SavedCollection[])=>void};
export async function playlistFile(action:'import'|'export'|'artwork',id?:string){
 if(!native)throw new Error('Open musicOS desktop to choose a file.');
 const filters=action==='artwork'?[{name:'Artwork',extensions:['png','jpg','jpeg','webp']}]:[{name:'Playlist',extensions:['m3u','m3u8']}];
 const path=action==='export'?await save({filters,defaultPath:'musicOS playlist.m3u8'}):await open({multiple:false,directory:false,filters});
 if(!path||Array.isArray(path))return null;
 return call('playlist_file',{action,id,path});
}
/** What an M3U import could not match, short enough to read. */
export function missingSongs({imported,missing}:{imported:number;missing:string[]}){
 if(!missing.length)return '';
 const names=missing.slice(0,3).map(path=>path.split(/[\\/]/).pop()).join(', ');
 return `Imported ${imported} ${imported===1?'song':'songs'}. ${missing.length} ${missing.length===1?'was':'were'} not in your library: ${names}${missing.length>3?` and ${missing.length-3} more`:''}.`;
}
export const PlaylistArtwork=memo(function PlaylistArtwork({item,library}:{item:SavedCollection;library:Library}){
 const tone=useCollectionTone(item.kind==='audio',`${item.artwork_choice}|${item.artwork}|${item.track_ids.join(',')}`);
 const tracks=item.track_ids.map(id=>library.tracks.find(t=>t.id===id)).filter((t):t is Track=>!!t);
 const covers=[...new Set(tracks.map(t=>t.cover_art_path).filter(Boolean))].slice(0,4);
 const builtin=collectionCover(item.artwork_choice);
 return <span className="playlist-artwork-tone" ref={tone}>{builtin?<img className="cover" src={builtin} alt={`${item.name} cover`}/>:item.artwork&&item.artwork_choice!=='collage'?<Cover src={item.artwork} title={item.name}/>:<div className={`playlist-collage ${covers.length>1?'multiple':''}`} aria-label={`${item.name} artwork`}>{covers.length?Array.from({length:covers.length>1?4:1},(_,index)=><Cover key={index} src={covers[index%covers.length]} title={item.name}/>):<Icon name="Playlist"/>}</div>}</span>;
});
export function PlaylistDetail({finding,audioModel,item,library,onChange,children,actions,onDeleted,visibleTrackIds,editRequest}:Shared&{item:SavedCollection;children:ReactNode;actions:ReactNode;onDeleted:()=>void;scale:number;visibleTrackIds?:number[];editRequest?:number}){
 const [editing,setEditing]=useState(false),[adding,setAdding]=useState(false),[name,setName]=useState(item.name),[description,setDescription]=useState(item.description??''),[selected,setSelected]=useState<Set<number>>(new Set()),[busy,setBusy]=useState(false),[error,setError]=useState(''),[deleting,setDeleting]=useState(false),[suggestions,setSuggestions]=useState<{ids:number[];state:string;message:string}|null>(null);
 const root=useRef<HTMLElement>(null),sheet=useRef<HTMLDialogElement>(null),anchor=useRef<number|null>(null),state=useRef({item,selected,busy});state.current={item,selected,busy};
 const lookup=useMemo(()=>new Map(library.tracks.map(t=>[t.id,t])),[library.tracks]);
 const seconds=item.track_ids.reduce((sum,id)=>sum+(lookup.get(id)?.duration??0),0);
 const empty=!item.spark&&item.track_ids.length===0;
 function editDetails(){setName(item.name);setDescription(item.description??'');setEditing(true);}
 async function change(request:CollectionRequest){if(state.current.busy)throw Error('Wait for the current change');state.current.busy=true;setBusy(true);setError('');try{onChange(await call('collections',{request}));}catch(e){setError(errorText(e));throw e;}finally{state.current.busy=false;setBusy(false);}}
 async function file(action:'export'|'artwork'){setBusy(true);setError('');try{const result=await playlistFile(action,item.id);if(result)onChange(result.items);}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 useEffect(()=>{if(item.spark||empty)return;let alive=true;
  const refresh=()=>void displayData('playlist_suggestions',{id:item.id},true).then(value=>{if(alive)setSuggestions(value);}).catch(e=>{if(alive)setSuggestions({ids:[],state:'attention',message:errorText(e)});});
  const changed=(event:Event)=>{const command=(event as CustomEvent).detail;if(event.type==='musicos-library-changed'||!command||command==='playlist_suggestions')refresh();};
  refresh();window.addEventListener('musicos-display-invalidated',changed);window.addEventListener('musicos-library-changed',changed);return()=>{alive=false;window.removeEventListener('musicos-display-invalidated',changed);window.removeEventListener('musicos-library-changed',changed);};
 },[item.id,item.track_ids.join(',')]);
 useEffect(()=>{if(editRequest)setEditing(true);},[editRequest]);
 useLayoutEffect(()=>{if(editing&&!item.spark)sheet.current?.showModal();},[editing]);
 useEffect(()=>{if(item.spark)return;const clear=()=>root.current?.querySelectorAll('[data-playlist-insert]').forEach(row=>row.removeAttribute('data-playlist-insert'));const drag=(event:Event)=>{const value=(event as CustomEvent<SongDrag>).detail;clear();if(value.cancelled||state.current.busy)return;const row=document.elementFromPoint(value.x,value.y)?.closest<HTMLElement>('.track-row');if(!row||!root.current?.contains(row))return;const current=state.current.item,ids=[...new Set(value.ids??[value.id])];if(!ids.every(id=>current.track_ids.includes(id)))return;const target=Number(row.dataset.trackId);if(ids.includes(target)){songDragFeedback('Already here',false);return;}const box=row.getBoundingClientRect(),after=value.y>=box.top+box.height/2;const order=current.track_ids.filter(id=>!ids.includes(id));order.splice(order.indexOf(target)+(after?1:0),0,...current.track_ids.filter(id=>ids.includes(id)));const changed=order.some((id,index)=>id!==current.track_ids[index]);songDragFeedback(changed?`Move ${ids.length===1?'song':`${ids.length} songs`} ${after?'after':'before'} ${lookup.get(target)?.title??'this song'}`:'Already here',changed);if(!changed)return;if(!value.drop){row.dataset.playlistInsert=after?'after':'before';return;}void change({action:'reorder',id:current.id,track_ids:order}).then(()=>haptic('drop',current.id)).catch(()=>{});};window.addEventListener('musicos-song-drag',drag);return()=>{clear();window.removeEventListener('musicos-song-drag',drag);};},[item.id,lookup]);
 function select(id:number,_index:number,event:React.MouseEvent){const visible=visibleTrackIds??item.track_ids,index=visible.indexOf(id),start=anchor.current===null?-1:visible.indexOf(anchor.current);setSelected(old=>{if(event.shiftKey&&start>=0&&index>=0)return new Set(visible.slice(Math.min(start,index),Math.max(start,index)+1));anchor.current=id;if(event.metaKey||event.ctrlKey){const next=new Set(old);next.has(id)?next.delete(id):next.add(id);return next;}return new Set([id]);});}
 function remove(ids=[...selected]){if(ids.length)void change({action:'remove',id:item.id,track_ids:ids}).then(()=>setSelected(new Set())).catch(()=>{});}
 function setup(){window.dispatchEvent(new CustomEvent('musicos-open-audio-settings',{detail:{page:'spark'}}));}
 const tools=<div className="playlist-tools sketch-actions">
   {!empty&&<>
    {!item.spark&&<button className="playlist-add-action" disabled={busy} onClick={()=>setAdding(true)}><Icon name="Playlist"/>Add Music</button>}
    <button onClick={editDetails}><Icon name="File"/>{item.spark?'Edit rules':'Edit details'}</button>
    {selected.size>0&&!item.spark&&<button disabled={busy} onClick={()=>remove()}><Icon name="Delete"/>Remove {selected.size} songs</button>}
   </>}
   {deleting?<><button disabled={busy} onClick={()=>void change({action:'delete',id:item.id}).then(onDeleted).catch(()=>{})}>Confirm delete</button><button onClick={()=>setDeleting(false)}>Cancel</button></>:<button onClick={()=>setDeleting(true)}><Icon name="Delete"/>Delete {item.spark?'Smart playlist':'playlist'}</button>}
 </div>;
 return <article ref={root} className="playlist-detail" data-empty-playlist={empty||undefined}>
  <header className="playlist-hero" data-playlist-tools={!empty||undefined} data-collection-tone="true" data-manual-collection={!item.spark&&!empty?item.id:undefined}>
   <PlaylistArtwork item={item} library={library}/>
   <div className="playlist-heading">
    <small>{item.spark?'Smart playlist':'Playlist'}</small>
    <h1>{item.name}</h1>
    {item.description&&<p>{item.description}</p>}
    {!empty&&<><p>{item.track_ids.length} {item.track_ids.length===1?'song':'songs'} · {collectionDuration(seconds)}</p>{actions}</>}
   </div>
   {!empty&&tools}
   {empty&&<Overflow items={[{label:'Edit details',icon:'File',onSelect:editDetails},{label:'Delete playlist',icon:'Delete',onSelect:()=>setDeleting(true)}]}/>}
  </header>
  {empty&&deleting&&tools}
  {error&&<p role="alert">{error}</p>}
  {empty?<section className="playlist-empty-drop" data-manual-collection={item.id} aria-label="Add songs to playlist">
   <Icon name="Playlist"/>
   <div><h2>No songs yet</h2><p>Drag songs here from your library.</p></div>
   <button className="sketch-button" disabled={busy} onClick={()=>setAdding(true)}><Icon name="Plus"/>Add Music</button>
  </section>:item.spark?<>{editing&&<SmartEditor item={item} onChange={onChange} onClose={()=>setEditing(false)}/>}<CoverChoice preview={<PlaylistArtwork item={item} library={library}/>} value={item.artwork_choice??'collage'} onChange={artwork_choice=>void change({action:'cover',id:item.id,artwork_choice}).catch(()=>{})}/>{children}</>:<TrackSelection.Provider value={{ids:selected,select,remove,canRemove:true,selectAll:()=>setSelected(new Set(visibleTrackIds??item.track_ids))}}>{children}</TrackSelection.Provider>}
 {editing&&!item.spark&&<dialog ref={sheet} className="playlist-details-sheet song-selector" aria-label="Edit playlist details" onCancel={e=>{e.preventDefault();setEditing(false);}}><header><h2>Edit playlist</h2><button aria-label="Close playlist details" onClick={()=>setEditing(false)}>×</button></header><form onSubmit={e=>{e.preventDefault();void (async()=>{try{await change({action:'rename',id:item.id,name});await change({action:'describe',id:item.id,description});setEditing(false);}catch{}})();}}><label>Name<input aria-label="Playlist name" required maxLength={120} value={name} onChange={e=>setName(e.target.value)}/></label><label>Description<textarea aria-label="Playlist description" maxLength={2000} value={description} onChange={e=>setDescription(e.target.value)}/></label><CoverChoice preview={<PlaylistArtwork item={item} library={library}/>} value={item.artwork_choice??(item.artwork?'custom':'collage')} onChange={artwork_choice=>void change({action:'cover',id:item.id,artwork_choice}).catch(()=>{})}/><button type="button" disabled={busy} onClick={()=>void file('artwork')}><Icon name="File"/>Choose image file</button><button className="sketch-button" disabled={busy}>Done</button></form></dialog>}
 {adding&&<SongSelector tracks={library.tracks} selected={null} onSelect={()=>{}} added={item.track_ids} onAdd={track_ids=>change({action:'add',id:item.id,track_ids})} onClose={()=>setAdding(false)}/>}
 {!item.spark&&!finding&&!empty&&<section className="playlist-suggestions" aria-label="Suggested additions"><h2>Suggested additions</h2>{audioModel?.installation?.running?<p role="status">Preparing the audio model… Your music stays on this device.</p>:suggestions?.message&&<p>{suggestions.message}</p>}{suggestions?.state==='empty'&&<button onClick={()=>setAdding(true)}>Choose a starting song</button>}{suggestions&&['setup','analysis','attention'].includes(suggestions.state)&&!audioModel?.installation?.running&&<button className="audio-suggestions-action" onClick={setup}><Icon name="AudioBot"/><span>{suggestions.state==='analysis'?'Prepare audio suggestions':'Set up audio suggestions'}</span><Icon name="Back"/></button>}{suggestions?.ids.filter(id=>!item.track_ids.includes(id)).map(id=>{const track=lookup.get(id);return track?<div className="suggested-song" key={id} onPointerDown={event=>{if(track.available&&!(event.target as Element).closest("button,a,input"))startSongDrag(event,track);}}><Cover src={track.cover_art_path} title={track.album}/><span><strong>{track.title}</strong><small>{track.artist}</small></span><PreviewButton track={track}/><button className="suggestion-add" aria-label={`Add ${track.title}`} disabled={busy} onClick={()=>void change({action:'add',id:item.id,track_ids:[id]}).catch(()=>{})}><Icon name="Plus"/></button></div>:null;})}</section>}
 </article>;
}

export function AudioSparkDetail({item,library,onChange,children,actions,onDeleted,editRequest}:Shared&{item:SavedCollection;children:ReactNode;actions:ReactNode;onDeleted:()=>void;scale:number;visibleTrackIds?:number[];editRequest?:number}){
 const [targetCount,setTargetCount]=useState(item.target_count??25);
 const [editing,setEditing]=useState(false),[name,setName]=useState(item.name),[description,setDescription]=useState(item.description??''),[busy,setBusy]=useState(false),[error,setError]=useState(''),[deleting,setDeleting]=useState(false),[operation,setOperation]=useState(''),[message,setMessage]=useState('');
 useEffect(()=>{if(editRequest)setEditing(true);},[editRequest]);
 const lookup=useMemo(()=>new Map(library.tracks.map(t=>[t.id,t])),[library.tracks]);const seconds=item.track_ids.reduce((total,id)=>total+(lookup.get(id)?.duration??0),0),artistCount=new Set(item.track_ids.map(id=>lookup.get(id)?.artist).filter(Boolean)).size;
 async function update(request:CollectionRequest){if(busy)return;setOperation(request.action);setMessage('');setBusy(true);setError('');try{onChange(await call('collections',{request}));return true;}catch(e){setError(errorText(e));return false;}finally{setBusy(false);}}
 async function audio(action:'refresh'|'as_playlist'|'duplicate'){if(busy)return;setOperation(action);setMessage('');setBusy(true);setError('');try{const result=await call('sparklist',{request:action==='refresh'?{action,id:item.id}:{action,id:item.id,name:action==='duplicate'?`${item.name} copy`:`${item.name} — playlist`}});onChange(result.items);setMessage(action==='refresh'?'Mix refreshed. Your playing queue stays unchanged.':action==='duplicate'?'Saved a new Sparklist with this exact sequence.':'Saved as a playlist with this exact song order.');}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 async function saveDetails(){if(busy)return;setOperation('details');setMessage('');setBusy(true);setError('');try{await call('collections',{request:{action:'rename',id:item.id,name}});await call('collections',{request:{action:'describe',id:item.id,description}});onChange(await call('collections',{request:{action:'length',id:item.id,target_count:targetCount}}));setEditing(false);setMessage('Sparklist details saved.');}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 return <article className="playlist-detail audio-spark-detail" aria-busy={busy}><header className="playlist-hero" data-collection-tone="true"><PlaylistArtwork item={item} library={library}/><div><small className="spark-detail-kind"><Icon name="Sparklist"/>Sparklist</small><h1>{item.name}</h1>{item.description&&<p>{item.description}</p>}<p>{item.track_ids.length} {item.track_ids.length===1?'song':'songs'} · {collectionDuration(seconds)} · {artistCount} {artistCount===1?'artist':'artists'}</p>{actions}</div></header>
 <div className="spark-detail-toolbar"><div className="playlist-tools sketch-actions"><button className="spark-soft-action" aria-pressed={editing} disabled={busy} onClick={()=>setEditing(!editing)}><Icon name="Metadata"/>Edit details</button><button className="spark-soft-action" disabled={busy} onClick={()=>void audio('refresh')}><Icon name="sync"/>{busy&&operation==='refresh'?'Refreshing mix…':'Refresh mix'}</button><Overflow items={[{label:'Save as new Sparklist',icon:'Sparklist',disabled:busy,onSelect:()=>void audio('duplicate')},{label:'Save sequence as playlist',icon:'Playlist',disabled:busy,onSelect:()=>void audio('as_playlist')},{label:'Delete Sparklist',icon:'Delete',disabled:busy,onSelect:()=>setDeleting(true)}]}/></div><p className="spark-sequence-note"><Icon name="queue"/>Your saved sequence stays the same until you refresh with your saved mix settings.</p></div>
 {message&&<p className="spark-detail-message" role="status">{message}</p>}{busy&&operation==='as_playlist'&&<p className="spark-detail-message" role="status">Saving this sequence as a playlist…</p>}{error&&<p className="spark-inline-error" role="alert">{error}</p>}
 {deleting&&<section className="spark-delete-confirm" role="alert"><div><strong>Delete {item.name}?</strong><p>The music files and your playing queue stay on this device.</p></div><button className="spark-soft-action" disabled={busy} onClick={()=>setDeleting(false)}>Cancel</button><button className="spark-soft-action" disabled={busy} onClick={async()=>{if(await update({action:'delete',id:item.id}))onDeleted();}}><Icon name="Delete"/>Confirm delete</button></section>}
 {editing&&<section className="playlist-editor spark-detail-editor" aria-label="Sparklist details"><form onSubmit={e=>{e.preventDefault();void saveDetails();}}><h2>Edit your Sparklist</h2><label>Name<input autoFocus required maxLength={120} value={name} onChange={e=>setName(e.target.value)}/></label><label>Description<textarea maxLength={2000} value={description} onChange={e=>setDescription(e.target.value)}/></label><SparkLength value={targetCount} onChange={setTargetCount} disabled={busy}/><small>Length applies the next time you refresh this mix.</small><div className="spark-step-footer"><button type="button" className="spark-soft-action" disabled={busy} onClick={()=>{setName(item.name);setDescription(item.description??'');setTargetCount(item.target_count??25);setEditing(false);}}>Cancel</button><button className="sketch-button" disabled={busy||!name.trim()}>Save details</button></div></form><div className="spark-detail-artwork"><h3>Cover artwork</h3><CoverChoice spark preview={<PlaylistArtwork item={item} library={library}/>} value={item.artwork_choice??'auto/1'} onChange={artwork_choice=>void update({action:'cover',id:item.id,artwork_choice})}/></div></section>}{children}</article>;
}
