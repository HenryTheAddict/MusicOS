import {useRef,useState} from 'react';
import {activeCustomTheme,appearance,baseAppearance,customAppearance,defaultAppearance,themePalette} from './appearance';
import {playerTheme} from './playerTheme';
import type {Preferences,Appearance,CustomTheme} from './types';
import SecondaryAction from './SecondaryAction';
import SegmentedControl from './SegmentedControl';
import ThemedChoice from './ThemedChoice';

const modes=[{value:'light',label:'Light'},{value:'dark',label:'Dark'}] as const;
const sources=[{value:'artwork',label:'From artwork'},{value:'blue',label:'Original blue'},{value:'custom',label:'Custom'}];
type Draft=Omit<CustomTheme,'id'>&{id?:string};

type ThemeColors=Pick<Appearance,'accent'|'saturation'|'tint'>;
function ColorFields({value,showAccent,onChange}:{value:ThemeColors;showAccent:boolean;onChange:(patch:Partial<ThemeColors>)=>void}){
 return <>
  {showAccent&&<label className="settings-group-row">Accent<input aria-label="Custom accent" type="color" value={value.accent} onChange={e=>onChange({accent:e.target.value})}/></label>}
  <label className="settings-group-row">Saturation<input aria-label="Theme saturation" type="range" min="0" max="150" value={value.saturation} onChange={e=>onChange({saturation:+e.target.value})}/><output>{value.saturation}%</output></label>
  <label className="settings-group-row">Surface tint<input aria-label="Theme surface tint" type="range" min="0" max="40" value={value.tint} onChange={e=>onChange({tint:+e.target.value})}/><output>{value.tint}%</output></label>
 </>;
}

export default function AppearanceControls({preferences,onChange}:{preferences:Preferences;onChange:(p:Preferences)=>void}){
 const base=baseAppearance(preferences),theme=activeCustomTheme(preferences),themes=preferences.custom_themes??[];
 const [draft,setDraft]=useState<Draft|null>(null),[deleting,setDeleting]=useState(false);
 const [previewMode,setPreviewMode]=useState<'light'|'dark'>('light');
 const newButton=useRef<HTMLButtonElement>(null),opener=useRef<HTMLButtonElement>(null);
 const managing=!!draft||deleting;
 function update(patch:Partial<Preferences>){
  const next={...preferences,appearance:base,...patch};
  onChange({...next,coverflow_colors:appearance(next).source==='artwork'});
 }
 function select(value:string){
  if(value.startsWith('theme:'))update({active_custom_theme:value.slice(6)});
  else update({appearance:{...base,source:value as Appearance['source']},active_custom_theme:null});
 }
 function edit(value:Draft,button:HTMLButtonElement){
  opener.current=button;
  setPreviewMode(base.mode==='dark'||base.mode==='system'&&matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light');
  setDraft(value);
 }
 function close(focus:HTMLButtonElement|null=opener.current){
  setDraft(null);setDeleting(false);
  focus?.focus({preventScroll:true});
 }
 function save(){
  if(!draft?.name.trim())return;
  const {id,name,accent,saturation,tint}=draft;
  const saved={id:id??crypto.randomUUID(),name:name.trim(),accent,saturation,tint};
  update({custom_themes:draft.id?themes.map(item=>item.id===saved.id?saved:item):[...themes,saved],active_custom_theme:saved.id});
  close();
 }
 function remove(){
  if(!theme)return;
  update({custom_themes:themes.filter(item=>item.id!==theme.id),active_custom_theme:null});
  close(newButton.current);
 }
 return <section className="appearance-controls settings-tile" aria-label="Theme">
  <h2>Theme</h2>
  <div className="settings-group-row"><label>Appearance</label><ThemedChoice label="Appearance mode" value={base.mode} onChange={mode=>update({appearance:{...base,mode:mode as Appearance['mode']}})} options={['system','light','dark'].map(value=>({value,label:value[0].toUpperCase()+value.slice(1),icon:value==='light'?'Light mode':value==='dark'?'Dark Mode':'System'}))}/></div>
  <div className="settings-group-row"><label>Colors</label><ThemedChoice label="Theme colors" value={theme?`theme:${theme.id}`:base.source} onChange={select} disabled={managing} options={[...sources,...themes.map(item=>({value:`theme:${item.id}`,label:item.name}))]}/></div>
  {!theme&&!draft&&<ColorFields value={base} showAccent={base.source==='custom'} onChange={patch=>update({appearance:{...base,...patch}})}/>}
  <div className="theme-actions">
   <SecondaryAction ref={newButton} icon="Plus" type="button" aria-disabled={managing} onClick={e=>{if(!managing)edit({...appearance(preferences),name:''},e.currentTarget);}}>New theme</SecondaryAction>
   {theme&&<>
    <SecondaryAction type="button" aria-disabled={managing} onClick={e=>{if(!managing)edit(theme,e.currentTarget);}}>Edit theme</SecondaryAction>
    <SecondaryAction type="button" aria-disabled={managing} onClick={e=>{if(!managing)edit({...theme,id:undefined,name:theme.name.length<=43?`${theme.name} copy`:''},e.currentTarget);}}>Duplicate</SecondaryAction>
    <SecondaryAction type="button" aria-expanded={deleting} aria-disabled={managing} onClick={e=>{if(!managing){opener.current=e.currentTarget;setDeleting(true);}}}>Delete theme</SecondaryAction>
   </>}
   <SecondaryAction icon="sync" type="button" aria-disabled={managing} onClick={()=>{if(!managing)update({appearance:defaultAppearance,active_custom_theme:null});}}>Reset theme</SecondaryAction>
  </div>
  {draft&&<form className="theme-editor" aria-label={draft.id?'Edit custom theme':'Create custom theme'} onSubmit={e=>{e.preventDefault();save();}} onKeyDown={e=>{if(e.key==='Escape'&&!e.defaultPrevented){e.stopPropagation();close();}}}>
   <h3>{draft.id?'Edit custom theme':'Create custom theme'}</h3>
   <label className="theme-name">Theme name<input type="text" value={draft.name} required maxLength={48} autoFocus onChange={e=>setDraft({...draft,name:e.target.value})}/></label>
   <ColorFields value={draft} showAccent onChange={patch=>setDraft({...draft,...patch})}/>
   <div className="theme-preview-controls"><span>Preview</span><SegmentedControl label="Preview appearance" options={[...modes]} value={previewMode} onChange={setPreviewMode}/></div>
   <div className="theme-preview" style={playerTheme(themePalette(customAppearance(previewMode,draft),null,false))}><span>Sample text</span><small>Secondary text</small><span className="theme-preview-accent">Accent</span></div>
   <div className="theme-actions"><SecondaryAction className="theme-save" type="submit" disabled={!draft.name.trim()}>Save theme</SecondaryAction><SecondaryAction type="button" onClick={()=>close()}>Cancel</SecondaryAction></div>
  </form>}
  {deleting&&theme&&<div className="theme-editor" role="group" aria-label="Confirm theme deletion" onKeyDown={e=>{if(e.key==='Escape'){e.stopPropagation();close();}}}>
   <h3>Delete {theme.name}?</h3><p>This removes the saved theme and restores your previous colors.</p>
   <div className="theme-actions"><SecondaryAction type="button" autoFocus onClick={()=>close()}>Cancel</SecondaryAction><SecondaryAction type="button" onClick={remove}>Delete permanently</SecondaryAction></div>
  </div>}
 </section>;
}
