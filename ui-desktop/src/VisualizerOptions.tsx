import {isWebVisualizer,movingIconsPreset,visualizerCatalog,type VisualizerPreferences} from './visualizer';
import ThemedChoice from './ThemedChoice';
import ThemedSwitch from './ThemedSwitch';
import {useVisualizerColor} from './visualizerColor';
export default function VisualizerOptions({value,onChange,fallback=false,picker=true}:{value:VisualizerPreferences;onChange:(p:VisualizerPreferences)=>void;fallback?:boolean;picker?:boolean}){
 const manualOnly=isWebVisualizer(value.preset);
 const {hdr,highRange}=useVisualizerColor(manualOnly);
 // Native styles draw to their own HDR surface; they only need a display that can show it.
 const canHDR=manualOnly?Boolean(hdr):highRange;
 const update=(patch:Partial<VisualizerPreferences>)=>onChange({...value,...patch});
 return <section className="visualizer-options" aria-label="Visualizer options">
  {picker&&<div className="visualizer-option"><span>Effect</span><ThemedChoice label="Visualizer effect" value={value.preset} onChange={preset=>update({preset})} options={visualizerCatalog.map(p=>({value:p.id,label:p.name}))}/></div>}
  <div className="visualizer-option"><span>Preset changes</span><ThemedChoice label="Preset changes" disabled={manualOnly} value={value.rotation} onChange={rotation=>update({rotation:rotation as VisualizerPreferences['rotation']})} options={[{value:'manual',label:'Manual'},{value:'each_song',label:'Each song'},{value:'timed',label:'Timed'},{value:'beats',label:'Beats'}]}/></div>
  {value.rotation==='timed'&&<div className="visualizer-option"><span>Interval</span><ThemedChoice label="Timed interval" disabled={manualOnly} value={String(value.timed_seconds)} onChange={v=>update({timed_seconds:Number(v) as 15|30|60})} options={[15,30,60].map(v=>({value:String(v),label:`${v} seconds`}))}/></div>}
  {value.rotation==='beats'&&<><div className="visualizer-option"><span>Interval</span><ThemedChoice label="Beat interval" disabled={manualOnly} value={String(value.beat_interval)} onChange={v=>update({beat_interval:Number(v) as 16|32|64})} options={[16,32,64].map(v=>({value:String(v),label:`${v} beats`}))}/></div>{!manualOnly&&fallback&&<p className="visualizer-fallback" role="status">No reliable beat timing yet. Changing every 30 seconds.</p>}</>}
  {manualOnly&&<p className="visualizer-fallback">{value.preset===movingIconsPreset?'Moving icons':'Beat pulse'} is manual only. Rotation applies to the other styles.</p>}
  <div className="visualizer-toggles">
   <ThemedSwitch label="Album colors" checked={!!value.album_colors} onChange={album_colors=>update({album_colors})}/>
   <ThemedSwitch label="HDR highlights" checked={Boolean(canHDR&&value.hdr)} disabled={!canHDR} onChange={hdr=>update({hdr})}/>
   <ThemedSwitch label="Beat Sync" checked={value.beat_sync} onChange={beat_sync=>update({beat_sync})}/>
   <ThemedSwitch label="Visualizer lyrics" checked={value.lyrics} onChange={lyrics=>update({lyrics})}/>
   <ThemedSwitch label="Show cover" checked={value.show_cover!==false} onChange={show_cover=>update({show_cover})}/>
   <ThemedSwitch label="Song name" checked={value.show_song_name!==false} onChange={show_song_name=>update({show_song_name})}/>
  </div>
  {!canHDR&&<p className="visualizer-fallback">HDR needs a display that supports it.</p>}
 </section>;
}
