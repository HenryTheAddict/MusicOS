import {useViewActive} from './ViewScope';
import {invalidateDisplay} from './displayData';
import {Icon} from './components';
import FileWriteOption from './FileWriteOption';
import MetadataFields,{displayMetadata,fieldLabel,tagPatch,type FieldOptions,type MetadataDraft,type MetadataField} from './MetadataFields';
import {Cover} from './components';
import {useEffect,useMemo,useRef,useState} from "react";
import {useVirtualizer} from "@tanstack/react-virtual";
import {call,errorText} from "./bridge";
import type {Track,Album} from "./types";
const fields=['artist','album','album_artist','genre','year','track_number','disc_number'] as const;
export default function BatchMetadata({tracks,albums=[],initialIds=[],onRefresh,onDirtyChange,onBusyChange,onSaved,options}:{options?:FieldOptions;onSaved?:(message:string,batches?:number)=>void;albums?:Album[];tracks:Track[];initialIds?:number[];onRefresh:()=>Promise<void>;onDirtyChange?:(dirty:boolean)=>void;onBusyChange?:(busy:boolean)=>void}) {
  const active=useViewActive();
  const [detail,setDetail]=useState(initialIds.length>0),[outdated,setOutdated]=useState(false);
  useEffect(()=>{if(initialIds.length){setSelected(new Set(initialIds));setDetail(true);setView('songs');setReviewing(false);}},[initialIds.join(',')]);
  useEffect(()=>{const changed=(e:Event)=>{if(!['analysis','favorites'].includes((e as CustomEvent).detail?.reason))setOutdated(true);};window.addEventListener('musicos-library-changed',changed);return()=>window.removeEventListener('musicos-library-changed',changed);},[]);
  const [view,setView]=useState<'albums'|'songs'>(initialIds.length?'songs':'albums');
  const [query,setQuery]=useState("");
  const [selected,setSelected]=useState(()=>new Set(initialIds));
  const [draft,setDraft]=useState<MetadataDraft>({});
  const [write,setWrite]=useState(false),[fileReady,setFileReady]=useState(true),[revisions,setRevisions]=useState<[number,number][]>([]);
  const [reviewing,setReviewing]=useState(false);
  const [busy,setBusy]=useState(false),[message,setMessage]=useState(""),[error,setError]=useState("");
  useEffect(()=>onDirtyChange?.(Object.keys(draft).length>0),[draft,onDirtyChange]);
  useEffect(()=>{onBusyChange?.(busy);return()=>onBusyChange?.(false);},[busy,onBusyChange]);
  useEffect(()=>{if(selected.size!==1)setDraft(old=>{if(old.title===undefined)return old;const {title,...rest}=old;return rest;});},[selected.size]);
  const scroll=useRef<HTMLDivElement>(null);
  const matching=useMemo(()=>tracks.filter(t=>`${t.title} ${t.artist} ${t.album}`.toLowerCase().includes(query.trim().toLowerCase())),[tracks,query]);
  const matchingAlbums=useMemo(()=>albums.filter(album=>
    `${album.title} ${album.artist}`.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())
  ),[albums,query]);
  const pickLabel=view==='albums'?'albums':'songs';
  const hasMatches=view==='albums'?matchingAlbums.length>0:matching.length>0;
  function selectMatches(){
    const ids=view==='albums'?matchingAlbums.flatMap(album=>album.track_ids):matching.map(track=>track.id);
    setSelected(previous=>new Set([...previous,...ids]));
    setReviewing(false);
  }
  const rowHeight=3*parseFloat(getComputedStyle(document.documentElement).fontSize);
  const rows=useVirtualizer({count:matching.length,getScrollElement:()=>scroll.current,estimateSize:()=>rowHeight,overscan:4,enabled:active});
  const selectedTracks=tracks.filter(t=>selected.has(t.id));
  const records=selectedTracks.map(track=>({...track} as Record<string,unknown>));
  const edited=Object.keys(draft) as MetadataField[];
  function change(field:MetadataField,value:string|undefined){setReviewing(false);setError('');setDraft(old=>{const next={...old};if(value===undefined)delete next[field];else next[field]=value;return next;});}
  function toggle(id:number){setSelected(old=>{const next=new Set(old);next.has(id)?next.delete(id):next.add(id);return next;});setMessage("");setReviewing(false);}
  async function inspect(){
    const result=await call('metadata_files',{action:'inspect',ids:[...selected]});
    return (result.values??[]).map(value=>[Number(value.id),Number(value.revision)] as [number,number]);
  }
  async function review(){setError('');try{tagPatch(draft,records);setRevisions(await inspect());setFileReady(false);setWrite(true);setOutdated(false);setReviewing(true);}catch(e){setError(errorText(e));}}
  async function save(){
    if(busy||!edited.length||!selected.size)return;
    setBusy(true);setError("");setMessage("");
    try {
      const patch=tagPatch(draft,records);
      if(!Object.keys(patch).length){setMessage('These values already match the library.');return;}
      const count=await call("metadata_edit",{ids:[...selected],patch,writeFiles:reviewing&&write,revisions:reviewing?revisions:await inspect()});
      const text=`Saved details for ${count} ${count===1?'song':'songs'}.`;
      invalidateDisplay();if(onSaved)onSaved(text,1);else setMessage(text);
      setDraft({});setWrite(false);setReviewing(false);await onRefresh();
    }catch(e){setError(errorText(e));}finally{setBusy(false);}
  }
  return <section className="batch-metadata" aria-label="Edit library metadata">
    <header><h2>Edit metadata</h2><p>Pick songs, type what should change, then save. Anything you leave alone stays as it is.</p></header>
    <div className="metadata-split" data-detail={detail}><aside className="metadata-browser"><div className="size-options" role="group" aria-label="Edit selection"><button aria-pressed={view==='albums'} onClick={()=>setView('albums')}>Albums</button><button aria-pressed={view==='songs'} onClick={()=>setView('songs')}>Songs</button></div><fieldset disabled={busy} className="metadata-selection"><legend>Choose songs</legend>
      <label className="metadata-filter">Find {pickLabel}<input type="search" aria-label={`Find ${pickLabel} to edit`} value={query}
        onChange={event=>{setQuery(event.target.value);scroll.current?.scrollTo({top:0});}} placeholder={view==='albums'?'Album or artist':'Title, artist or album'}/></label>
      <div className="selection-actions">
        <output aria-live="polite">{selected.size} selected</output>
        <button type="button" disabled={!hasMatches} onClick={selectMatches}>Select matching {pickLabel}</button>
        <button type="button" disabled={!selected.size} onClick={()=>{setSelected(new Set());setReviewing(false);}}>Clear selection</button>
      </div>
      {view==='albums'?<div className="metadata-album-list">
        {matchingAlbums.map(album=>{
          const count=album.track_ids.filter(id=>selected.has(id)).length;
          const included=count===album.track_ids.length;
          return <button key={album.id} aria-pressed={included} data-partial={count>0&&!included||undefined} onClick={()=>{
            setSelected(previous=>{
              const next=new Set(previous),remove=album.track_ids.every(id=>next.has(id));
              for(const id of album.track_ids)remove?next.delete(id):next.add(id);
              return next;
            });
            setReviewing(false);
          }}>
            <Cover src={album.cover} title=""/>
            <span><strong>{album.title}</strong><small>{album.artist} · {album.track_ids.length} {album.track_ids.length===1?'song':'songs'}</small></span>
            {count>0&&<span className="metadata-partial-count">{count} selected</span>}
          </button>;
        })}
        {!matchingAlbums.length&&<p role="status">No matching albums.</p>}
      </div>:<div className="metadata-song-list" ref={scroll} style={{height:Math.min(16/3,Math.max(2,matching.length))*rowHeight}}><div style={{height:rows.getTotalSize(),position:'relative'}}>{rows.getVirtualItems().map(row=>{const track=matching[row.index];return <label key={track.id} className="metadata-song" style={{position:'absolute',top:0,left:0,right:0,height:row.size,transform:`translateY(${row.start}px)`}}><input type="checkbox" aria-label={`Select ${track.title} by ${track.artist}`} checked={selected.has(track.id)} onChange={()=>toggle(track.id)}/><span><strong>{track.title}</strong><small>{track.artist} · {track.album}</small></span></label>;})}</div>{!matching.length&&<p>No matching songs.</p>}</div>}
    </fieldset><button className="metadata-continue" disabled={!selected.size} onClick={()=>setDetail(true)}>Edit {selected.size} songs ›</button></aside><div className="metadata-inspector"><button className="metadata-back" onClick={()=>setDetail(false)}><Icon name="Back"/>Back to albums & songs</button>
    {selected.size?<MetadataFields rows={records} fields={selected.size===1?['title',...fields]:fields} draft={draft} onChange={change} options={options} clearable={['album_artist','genre','year','track_number','disc_number']} onSubmit={()=>{if(!reviewing)void save();}} disabled={busy||reviewing}/>:<p className="tag-inspector-empty">Choose albums or songs to edit them together.</p>}
    {reviewing&&<section className="metadata-bulk-review" aria-label="Review bulk changes"><h2>Review {selected.size} selected {selected.size===1?'song':'songs'}</h2>{edited.map(field=><p key={field}><strong>{fieldLabel[field]}</strong>: {displayMetadata(draft[field])}</p>)}<details className="tag-advanced" open={write||undefined} onToggle={event=>{if(!event.currentTarget.open)setWrite(false);}}><summary>Advanced · original file tags</summary><FileWriteOption ids={[...selected]} value={write} onChange={value=>{setWrite(value);setFileReady(false);}} onReady={setFileReady}/></details></section>}
    <footer className="metadata-action-footer"><output>{selected.size} {selected.size===1?'song':'songs'} · {edited.length} {edited.length===1?'change':'changes'}</output>{reviewing?<><button disabled={busy} onClick={()=>{setReviewing(false);setWrite(false);}}><Icon name="Back"/>Back</button><button className="primary" disabled={busy||outdated||(write&&!fileReady)} onClick={()=>void save()}>{busy?'Saving…':write?'Save and write file tags':'Save in musicOS'}</button></>:<><button disabled={busy||!selected.size||!edited.length} onClick={()=>void review()}>Save to files too…</button><button className="primary" disabled={busy||!selected.size||!edited.length} onClick={()=>void save()}>{busy?'Saving…':`Save ${selected.size} ${selected.size===1?'song':'songs'}`}</button></>}{message&&<p role="status">{message}</p>}{error&&<p className="inline-error" role="alert">{error}</p>}</footer>{outdated&&reviewing&&<p role="status">Your selection changed since review. Go back and review again before applying.</p>}</div></div>
  </section>;
}
