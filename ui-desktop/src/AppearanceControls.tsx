import {useId,useRef,useState} from 'react';
import {activeCustomTheme,appearance,baseAppearance,customAppearance,defaultAppearance,themePalette} from './appearance';
import {AssetIcon} from './AssetIcon';
import {playerTheme} from './playerTheme';
import type {Preferences,Appearance,CustomTheme} from './types';
import SecondaryAction from './SecondaryAction';
import SegmentedControl from './SegmentedControl';
import ThemedChoice from './ThemedChoice';

const modes=[{value:'light',label:'Light'},{value:'dark',label:'Dark'}] as const;
const sources=[{value:'artwork',label:'From artwork'},{value:'blue',label:'Original blue'},{value:'custom',label:'Custom'}];
const presets=[
 {label:'Blue',color:'#0064df'},
 {label:'Teal',color:'#1c7268'},
 {label:'Violet',color:'#7953b7'},
 {label:'Rose',color:'#a63853'},
 {label:'Amber',color:'#b26525'},
];
type Draft=Omit<CustomTheme,'id'>&{id?:string};

type ThemeColors=Pick<Appearance,'accent'|'saturation'|'tint'>;
function ColorSliders({value,onChange}:{value:ThemeColors;onChange:(patch:Partial<ThemeColors>)=>void}){
 return <>
  <label className="theme-row theme-slider-row"><span>Saturation</span><input aria-label="Theme saturation" aria-valuetext={`${value.saturation}%`} type="range" min="0" max="150" value={value.saturation} onChange={e=>onChange({saturation:+e.target.value})}/><span className="theme-slider-value" aria-hidden="true">{value.saturation}%</span></label>
  <label className="theme-row theme-slider-row"><span>Surface tint</span><input aria-label="Theme surface tint" aria-valuetext={`${value.tint}%`} type="range" min="0" max="40" value={value.tint} onChange={e=>onChange({tint:+e.target.value})}/><span className="theme-slider-value" aria-hidden="true">{value.tint}%</span></label>
 </>;
}

function ThemeEditor({draft,initialMode,onChange,onSave,onCancel}:{draft:Draft;initialMode:'light'|'dark';onChange:(patch:Partial<Draft>)=>void;onSave:()=>void;onCancel:()=>void}){
 const [previewMode,setPreviewMode]=useState(initialMode);
 const [hexInput,setHexInput]=useState<string|null>(null);
 const [hexBlurred,setHexBlurred]=useState(false);
 const hexId=useId(),headingId=useId();
 const title=draft.id?'Edit custom theme':'Create custom theme';
 const code=hexInput??draft.accent.toUpperCase();
 const valid=/^#?[0-9a-f]{6}$/i.test(code.trim());
 const showError=!valid&&hexBlurred;
 function chooseAccent(accent:string){
  setHexInput(null);setHexBlurred(false);onChange({accent});
 }
 function enterHex(value:string){
  setHexInput(value);setHexBlurred(false);
  const hex=value.trim();
  if(/^#?[0-9a-f]{6}$/i.test(hex))onChange({accent:`#${hex.replace(/^#/,'').toLowerCase()}`});
 }
 function finishHex(){
  if(valid)setHexInput(null);
  else setHexBlurred(true);
 }
 const preview=playerTheme(themePalette(customAppearance(previewMode,draft),null,false));
 return <form className="theme-editor" aria-labelledby={headingId} onSubmit={e=>{e.preventDefault();if(valid&&draft.name.trim())onSave();}} onKeyDown={e=>{if(e.key==='Escape'&&!e.defaultPrevented){e.stopPropagation();onCancel();}}}>
  <header className="theme-editor-heading"><h3 id={headingId}>{title}</h3><p>Try your colors in Light and Dark before saving.</p></header>
  <div className="theme-editor-layout">
   <div className="theme-editor-fields">
    <div className="theme-inset">
     <label className="theme-row"><span>Theme name</span><input className="theme-text-field" type="text" value={draft.name} required maxLength={48} autoFocus onChange={e=>onChange({name:e.target.value})}/></label>
    </div>
    <div className="theme-inset" role="group" aria-label="Theme colors">
     <div className="theme-row theme-preset-row"><span>Presets</span><div className="theme-swatches" role="group" aria-label="Accent presets">
      {presets.map(({label,color})=><button key={color} type="button" title={label} aria-label={label} aria-pressed={draft.accent.toLowerCase()===color} onClick={()=>chooseAccent(color)}><span style={{backgroundColor:color}}/></button>)}
     </div></div>
     <div className="theme-row"><span>Accent color</span><div className="theme-accent-fields">
      <input aria-label="Custom accent" title="Choose a custom accent color" type="color" value={draft.accent} onChange={e=>chooseAccent(e.target.value)}/>
      <input className="theme-text-field theme-hex" aria-label="Accent hex code" aria-invalid={showError||undefined} aria-describedby={showError?hexId:undefined} value={code} autoComplete="off" spellCheck={false} onChange={e=>enterHex(e.target.value)} onBlur={finishHex}/>
     </div></div>
     {showError&&<p className="theme-hex-error" id={hexId} role="status">Enter six hex digits, like #0064DF.</p>}
     <ColorSliders value={draft} onChange={onChange}/>
    </div>
   </div>
   <div className="theme-preview-panel">
    <div className="theme-row theme-preview-controls"><h4>Live preview</h4><SegmentedControl label="Preview appearance" options={[...modes]} value={previewMode} onChange={setPreviewMode}/></div>
    <div className="theme-preview" role="group" aria-label="Theme sample" style={preview}>
     <strong className="theme-preview-title">Library</strong>
     <div className="theme-preview-card">
      <span className="theme-preview-art"><AssetIcon name="Song" motion={false}/></span>
      <div><strong>Now playing</strong><span className="theme-preview-detail">Your music</span></div>
      <span className="theme-preview-play" aria-hidden="true"><AssetIcon name="tinyPlay" motion={false}/></span>
     </div>
     <div className="theme-preview-progress" aria-hidden="true"><span/></div>
    </div>
   </div>
  </div>
  <div className="theme-actions theme-editor-actions"><SecondaryAction type="button" onClick={onCancel}>Cancel</SecondaryAction><SecondaryAction className="theme-save" type="submit" disabled={!draft.name.trim()||!valid}>Save theme</SecondaryAction></div>
 </form>;
}

export default function AppearanceControls({preferences,onChange}:{preferences:Preferences;onChange:(p:Preferences)=>void}){
 const base=baseAppearance(preferences),theme=activeCustomTheme(preferences),themes=preferences.custom_themes??[];
 const [draft,setDraft]=useState<Draft|null>(null),[deleting,setDeleting]=useState(false);
 const previewMode=useRef<'light'|'dark'>('light');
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
  previewMode.current=base.mode==='dark'||base.mode==='system'&&matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light';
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
  <div className="theme-inset">
   <div className="theme-row"><span>Appearance</span><ThemedChoice label="Appearance mode" value={base.mode} onChange={mode=>update({appearance:{...base,mode:mode as Appearance['mode']}})} options={['system','light','dark'].map(value=>({value,label:value[0].toUpperCase()+value.slice(1),icon:value==='light'?'Light mode':value==='dark'?'Dark Mode':'System'}))}/></div>
   <div className="theme-row"><span>Colors</span><ThemedChoice label="Theme colors" value={theme?`theme:${theme.id}`:base.source} onChange={select} disabled={managing} options={[...sources,...themes.map(item=>({value:`theme:${item.id}`,label:item.name}))]}/></div>
   {!theme&&!draft&&<>
    {base.source==='custom'&&<label className="theme-row"><span>Accent color</span><input aria-label="Custom accent" type="color" value={base.accent} onChange={e=>update({appearance:{...base,accent:e.target.value}})}/></label>}
    <ColorSliders value={base} onChange={patch=>update({appearance:{...base,...patch}})}/>
   </>}
  </div>
  <div className="theme-actions">
   <SecondaryAction ref={newButton} icon="Plus" type="button" aria-disabled={managing} onClick={e=>{if(!managing)edit({...appearance(preferences),name:''},e.currentTarget);}}>New theme</SecondaryAction>
   {theme&&<>
    <SecondaryAction type="button" aria-disabled={managing} onClick={e=>{if(!managing)edit(theme,e.currentTarget);}}>Edit theme</SecondaryAction>
    <SecondaryAction type="button" aria-disabled={managing} onClick={e=>{if(!managing)edit({...theme,id:undefined,name:theme.name.length<=43?`${theme.name} copy`:''},e.currentTarget);}}>Duplicate</SecondaryAction>
    <SecondaryAction type="button" aria-expanded={deleting} aria-disabled={managing} onClick={e=>{if(!managing){opener.current=e.currentTarget;setDeleting(true);}}}>Delete theme</SecondaryAction>
   </>}
   <SecondaryAction icon="sync" type="button" aria-disabled={managing} onClick={()=>{if(!managing)update({appearance:defaultAppearance,active_custom_theme:null});}}>Reset theme</SecondaryAction>
  </div>
  {draft&&<ThemeEditor draft={draft} initialMode={previewMode.current} onChange={patch=>setDraft(current=>current&&{...current,...patch})} onSave={save} onCancel={()=>close()}/>}
  {deleting&&theme&&<div className="theme-editor" role="group" aria-label="Confirm theme deletion" onKeyDown={e=>{if(e.key==='Escape'){e.stopPropagation();close();}}}>
   <h3>Delete {theme.name}?</h3><p>This removes the saved theme and restores your previous colors.</p>
   <div className="theme-actions"><SecondaryAction type="button" autoFocus onClick={()=>close()}>Cancel</SecondaryAction><SecondaryAction type="button" onClick={remove}>Delete permanently</SecondaryAction></div>
  </div>}
 </section>;
}
