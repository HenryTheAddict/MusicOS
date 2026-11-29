import {useEffect,useLayoutEffect,useRef,useState} from 'react';
import {useMenuPresentation} from './menuPresentation';
import * as Dropdown from '@radix-ui/react-dropdown-menu';
import {Icon} from './components';
import ThemedSwitch from './ThemedSwitch';
import type {Album,Library,LibraryFilters} from './types';
export const defaultFilters:LibraryFilters={sort:'recent',genre:'',quality:'all',favorites:false,availability:'all',separate_singles:false};
export const sortChoices:{value:LibraryFilters['sort'];label:string}[]=[
 {value:'recent',label:'Recently Added'},
 {value:'title',label:'Album Name'},
 {value:'artist',label:'Artist'},
 {value:'year_desc',label:'Year (Newest)'},
 {value:'year_asc',label:'Year (Oldest)'},
];
export interface ActiveFilterTag {key:string;label:string;clear:(filters:LibraryFilters)=>LibraryFilters}
export function activeFilterTags(filters:LibraryFilters):ActiveFilterTag[]{
 const tags:ActiveFilterTag[]=[];
 if(filters.genre)tags.push({key:'genre',label:filters.genre,clear:f=>({...f,genre:''})});
 if(filters.quality!=='all')tags.push({key:'quality',label:filters.quality[0].toUpperCase()+filters.quality.slice(1),clear:f=>({...f,quality:'all'})});
 if(filters.availability!=='all')tags.push({key:'availability',label:filters.availability==='available'?'Available':'Unavailable',clear:f=>({...f,availability:'all'})});
 if(filters.favorites)tags.push({key:'favorites',label:'Favorites',clear:f=>({...f,favorites:false})});
 if(filters.separate_singles)tags.push({key:'separate_singles',label:'Singles & EPs',clear:f=>({...f,separate_singles:false})});
 return tags;
}
export function hasCustomFilters(filters:LibraryFilters){
 return filters.sort!==defaultFilters.sort||activeFilterTags(filters).length>0;
}
export function sortAlbums(albums:Album[],sort:LibraryFilters['sort']){
 return [...albums].sort((a,b)=>{
  if(sort==='title')return a.title.localeCompare(b.title);
  if(sort==='artist')return a.artist.localeCompare(b.artist)||a.title.localeCompare(b.title);
  if(sort==='year_desc'||sort==='year_asc'){
   const ay=a.year>0?a.year:null,by=b.year>0?b.year:null;
   if(ay===null&&by===null)return a.title.localeCompare(b.title);
   if(ay===null)return 1;
   if(by===null)return -1;
   return (sort==='year_desc'?by-ay:ay-by)||a.title.localeCompare(b.title);
  }
  return b.track_ids.reduce((m,id)=>Math.max(m,id),0)-a.track_ids.reduce((m,id)=>Math.max(m,id),0);
 });
}

type Choice = {value:string;label:string};
type ChoiceLayer = {label:string;container:HTMLDivElement|null;open:boolean;onOpenChange:(open:boolean)=>void};
function FilterChoice({label,container,open,onOpenChange,value,choices,onChange}:ChoiceLayer&{value:string;choices:Choice[];onChange:(value:string)=>void}) {
 return <div className="filter-field"><span>{label}</span><Dropdown.Root modal={false} open={open} onOpenChange={onOpenChange}>
  <Dropdown.Trigger className="filter-choice" aria-label={label}>
   <span>{choices.find(choice=>choice.value===value)?.label ?? value}</span>
   <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><path d="m4 6 4 4 4-4" strokeLinecap="round" strokeLinejoin="round"/></svg>
  </Dropdown.Trigger>
  {/* Stay in the top layer but outside the clipped, scrollable panel items. */}
  {container&&<Dropdown.Portal container={container}><Dropdown.Content className="filter-options" sideOffset={5} align="start" collisionPadding={8} aria-label={`${label} options`} onEscapeKeyDown={e=>e.stopPropagation()} onCloseAutoFocus={e=>{
   if(container.inert||!container.isConnected||container.querySelector('.filter-choice[aria-expanded="true"]'))e.preventDefault();
  }}>
   <Dropdown.RadioGroup value={value} onValueChange={onChange}>
    {choices.map(choice=><Dropdown.RadioItem className="filter-option" key={choice.value} value={choice.value}>
     <span>{choice.label}</span><Dropdown.ItemIndicator><svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.75" aria-hidden="true"><path d="m3 8 3 3 7-7" strokeLinecap="round" strokeLinejoin="round"/></svg></Dropdown.ItemIndicator>
    </Dropdown.RadioItem>)}
   </Dropdown.RadioGroup>
  </Dropdown.Content></Dropdown.Portal>}
 </Dropdown.Root></div>;
}

export default function LibraryFilter({library,value,onChange,matchCount,totalCount}:{library:Library;value:LibraryFilters;onChange:(value:LibraryFilters)=>void;matchCount?:number;totalCount?:number}){
 const root=useRef<HTMLDivElement>(null),trigger=useRef<HTMLButtonElement>(null);
 const menu=useMenuPresentation(trigger),{open,present,setOpen}=menu;
 const [activeChoice,setActiveChoice]=useState<string|null>(null);
 useLayoutEffect(()=>{if(!open)setActiveChoice(null);},[open]);
 useLayoutEffect(()=>{
  if(!present||!menu.content.current||!trigger.current)return;
  const node=menu.content.current;node.showPopover();
  const box=trigger.current.getBoundingClientRect();
  node.style.left=`${Math.max(8,Math.min(box.left,innerWidth-node.offsetWidth-8))}px`;
  const above=box.bottom+4+node.offsetHeight>innerHeight-8&&box.top>node.offsetHeight+8;
  node.dataset.side=above?'top':'bottom';node.style.top=`${above?box.top-node.offsetHeight-4:Math.min(box.bottom+4,Math.max(8,innerHeight-node.offsetHeight-8))}px`;
  const dismiss=()=>setOpen(false);
  window.addEventListener('resize',dismiss);
  return()=>{window.removeEventListener('resize',dismiss);if(node.matches(':popover-open'))node.hidePopover();};
 },[present]);
 useEffect(()=>{
  if(!open)return;
  const close=(e:PointerEvent)=>{if(!root.current?.contains(e.target as Node))setOpen(false);};
  const escape=(e:KeyboardEvent)=>{if(e.key==='Escape'&&!e.defaultPrevented){e.preventDefault();setOpen(false);trigger.current?.focus();}};
  window.addEventListener('pointerdown',close);window.addEventListener('keydown',escape);
  return()=>{window.removeEventListener('pointerdown',close);window.removeEventListener('keydown',escape);};
 },[open]);
 function set<K extends keyof LibraryFilters>(key:K,next:LibraryFilters[K]){onChange({...value,[key]:next});}
 const choice=(label:string):ChoiceLayer=>({
  label,container:menu.element,open:open&&activeChoice===label,
  onOpenChange:next=>setActiveChoice(current=>next?label:current===label?null:current),
 });
 const tags=activeFilterTags(value);
 const activeCount=tags.length;
 const customized=hasCustomFilters(value);
 return <div className="library-filter" ref={root}>
  <button className="library-filter-trigger" ref={trigger} aria-label="Filter" data-active={activeCount>0} aria-expanded={open} aria-controls="library-filter-panel" onClick={()=>setOpen(!open)}><Icon name="filter"/><span>Filter</span>{activeCount>0&&<span className="filter-badge" aria-hidden="true">{activeCount}</span>}</button>
  {tags.length>0&&<div className="filter-active-chips" role="group" aria-label="Active filters">
   {tags.map(tag=><button key={tag.key} className="filter-chip" aria-label={`Remove ${tag.label} filter`} onClick={()=>onChange(tag.clear(value))}><span>{tag.label}</span><Icon name="tinyX"/></button>)}
   {tags.length>1&&<button className="filter-chip-reset" onClick={()=>onChange(defaultFilters)}>Reset</button>}
  </div>}
  {present&&<div ref={menu.ref} popover="manual" inert={!open} data-state={open?'open':'closed'} onToggle={e=>{if(e.newState==='closed')setOpen(false);}} id="library-filter-panel" className="library-filter-panel menu-panel" role="region" aria-label="Library filters"><div className="menu-panel-surface"/><div className="menu-panel-items">
   <FilterChoice {...choice('Sort')} value={value.sort} onChange={v=>set('sort',v as LibraryFilters['sort'])} choices={sortChoices}/>
   <FilterChoice {...choice('Genre')} value={value.genre} onChange={v=>set('genre',v)} choices={[{value:'',label:'All genres'},...library.genres.map(g=>({value:g.name,label:g.name}))]}/>
   <FilterChoice {...choice('Quality')} value={value.quality} onChange={v=>set('quality',v as LibraryFilters['quality'])} choices={['all','lossless','lossy','mixed'].map(v=>({value:v,label:v==='all'?'All qualities':v[0].toUpperCase()+v.slice(1)}))}/>
   <FilterChoice {...choice('Availability')} value={value.availability} onChange={v=>set('availability',v as LibraryFilters['availability'])} choices={[{value:'all',label:'All songs'},{value:'available',label:'Available'},{value:'unavailable',label:'Includes unavailable songs'}]}/>
   <div className="filter-toggles"><ThemedSwitch label="Favorites only" checked={value.favorites} onChange={v=>set('favorites',v)}/><ThemedSwitch label="Separate Singles & EPs" checked={value.separate_singles} onChange={v=>set('separate_singles',v)}/></div>
   <div className="filter-footer">
    {matchCount!==undefined&&totalCount!==undefined&&<span className="filter-footer-count" role="status">{matchCount} of {totalCount} {totalCount===1?'album':'albums'}</span>}
    <button className="filter-reset" data-active={customized} onClick={()=>onChange(defaultFilters)}>Reset filters</button>
   </div>
  </div></div>}
 </div>;
}
export function filterAlbums(library:Library,filters:LibraryFilters){const tracks=new Map(library.tracks.map(t=>[t.id,t]));return library.albums.filter(a=>{const songs=a.track_ids.map(id=>tracks.get(id)).filter(t=>!!t);const quality=songs.length&&songs.every(t=>!!t.audio_quality)?songs.every(t=>t.audio_quality!.lossless)?'lossless':songs.every(t=>!t.audio_quality!.lossless)?'lossy':'mixed':'unknown';return (!filters.genre||songs.some(t=>t.genre===filters.genre))&&(filters.quality==='all'||filters.quality===quality)&&(!filters.favorites||songs.some(t=>t.favorited))&&(filters.availability==='all'||(filters.availability==='available'?songs.some(t=>t.available):songs.some(t=>!t.available)));});}
