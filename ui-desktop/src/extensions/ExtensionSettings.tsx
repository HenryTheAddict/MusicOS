import './extensions.css';
import {useEffect,useState} from 'react';
import {open as chooseFolder} from '@tauri-apps/plugin-dialog';
import {call,errorText,native} from '../bridge';
import SecondaryAction from '../SecondaryAction';
import ThemedSwitch from '../ThemedSwitch';
import {forgetExtensionStorage} from './api';
import ExtensionIcon from './ExtensionIcon';
import {extensionAction,loadExtensions,loadMarketplace,openExtension,useExtensions,useExtensionsLoaded} from './store';
import {newerVersion,permissionList,type Extension,type ExtensionRequest,type MarketplaceListing} from './types';

export const marketplaceUrl='https://github.com/HenryTheAddict/musicOS-Extentions';
export default function ExtensionSettings({active}:{active:boolean}){
 const installed=useExtensions(),loaded=useExtensionsLoaded();
 const [market,setMarket]=useState<MarketplaceListing[]|null>(null),[marketError,setMarketError]=useState(''),[loading,setLoading]=useState(false);
 const [expanded,setExpanded]=useState<string|null>(null),[busy,setBusy]=useState(''),[error,setError]=useState('');
 async function refresh(){
  setLoading(true);setMarketError('');
  try{setMarket(await loadMarketplace());}catch(reason){setMarketError(errorText(reason));}finally{setLoading(false);}
 }
 // The marketplace is contacted only once someone opens this page.
 useEffect(()=>{if(!active)return;if(!loaded)void loadExtensions();if(!market&&!loading)void refresh();},[active]);
 async function act(key:string,request:ExtensionRequest){
  setBusy(key);setError('');
  try{await extensionAction(request);setExpanded(null);}catch(reason){setError(errorText(reason));}finally{setBusy('');}
 }
 async function addFolder(){
  if(!native)return;
  const path=await chooseFolder({directory:true,multiple:false,title:'Choose an extension folder'});
  if(typeof path==='string')await act('folder',{action:'install_folder',path});
 }
 async function remove(item:Extension){forgetExtensionStorage(item.id);await act(item.id,{action:'remove',id:item.id});}
 const byId=new Map(installed.map(item=>[item.id,item])),available=market?.filter(item=>!byId.has(item.id))??[];
 const updates=new Map(market?.filter(item=>{const own=byId.get(item.id);return own&&!own.local&&newerVersion(item.version,own.version);}).map(item=>[item.id,item]));
 const access=(item:Parameters<typeof permissionList>[0])=>{const list=permissionList(item);return list.length?<ul>{list.map(line=><li key={line}>{line}</li>)}</ul>:<p>Needs no special access.</p>;};
 return <div className="extensions-settings">
  {error&&<p className="inline-error" role="alert">{error}</p>}
  <div className="extension-heading"><h2>Installed</h2><div><SecondaryAction icon="Open In Folder" disabled={!!busy} onClick={()=>void addFolder()}>Add from folder…</SecondaryAction></div></div>
  {installed.length?<div className="extension-list">{installed.map(item=>{const update=updates.get(item.id),details=expanded===item.id;return <article className="settings-tile extension-card" key={item.id}>
   <ExtensionIcon icon={item.icon} image={item.icon_image}/>
   <div><h3>{item.name}<small>{item.version}{item.local?' · From folder':''}</small></h3><p>{item.description}</p></div>
   <div className="extension-actions">
    {item.panel&&<SecondaryAction disabled={!item.enabled} onClick={()=>openExtension(item.id)}>Open</SecondaryAction>}
    <SecondaryAction expanded={details} aria-expanded={details} onClick={()=>setExpanded(details?null:item.id)}>{update?'Update':'Details'}</SecondaryAction>
    <ThemedSwitch label="" ariaLabel={`Turn on ${item.name}`} checked={item.enabled} disabled={busy===item.id} onChange={enabled=>void act(item.id,{action:'enable',id:item.id,enabled})}/>
   </div>
   {details&&<div className="extension-details"><small>{update?`Version ${update.version} by ${update.author} can:`:`By ${item.author}. This extension can:`}</small>{access(update??item)}<div>
    {update&&<SecondaryAction icon="Download" disabled={!!busy} onClick={()=>void act(item.id,{action:'install',id:item.id,version:update.version})}>{busy===item.id?'Updating…':`Update to ${update.version}`}</SecondaryAction>}
    {item.local&&<SecondaryAction icon="sync" disabled={!!busy} onClick={()=>void act(item.id,{action:'reload',id:item.id})}>Reload from folder</SecondaryAction>}
    <SecondaryAction icon="Delete" disabled={!!busy} onClick={()=>void remove(item)}>Remove with its data</SecondaryAction>
   </div></div>}
  </article>;})}</div>:<p className="extension-empty">Nothing installed yet. Pick something below, or add your own folder.</p>}
  <div className="extension-heading"><h2>Marketplace</h2><div><SecondaryAction icon="sync" disabled={loading} onClick={()=>void refresh()}>{loading?'Refreshing…':'Refresh'}</SecondaryAction><SecondaryAction icon="Metadata" onClick={()=>void call('open_provider',{url:marketplaceUrl}).catch(reason=>setError(errorText(reason)))}>Make your own</SecondaryAction></div></div>
  {marketError?<p className="inline-error" role="alert">{marketError}</p>:!market?<p className="extension-empty" role="status">Loading the marketplace…</p>:!available.length?<p className="extension-empty">{market.length?'You have everything in the marketplace.':'The marketplace is empty right now.'}</p>:
  <div className="extension-list">{available.map(item=>{const details=expanded===item.id;return <article className="settings-tile extension-card" key={item.id}>
   <ExtensionIcon icon={item.icon} image={item.icon_image}/>
   <div><h3>{item.name}<small>by {item.author}</small></h3><p>{item.description}</p></div>
   <div className="extension-actions"><SecondaryAction expanded={details} aria-expanded={details} onClick={()=>setExpanded(details?null:item.id)}>Get</SecondaryAction></div>
   {details&&<div className="extension-details"><small>Version {item.version}. This extension can:</small>{access(item)}<div><SecondaryAction icon="Download" disabled={!!busy} onClick={()=>void act(item.id,{action:'install',id:item.id,version:item.version})}>{busy===item.id?'Installing…':'Install'}</SecondaryAction></div></div>}
  </article>;})}</div>}
 </div>;
}
