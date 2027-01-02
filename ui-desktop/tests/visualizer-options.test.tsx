import {cleanup,fireEvent,render,screen,within} from '@testing-library/react';
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import VisualizerSettings from '../src/VisualizerSettings';
import {defaultVisualizer} from '../src/visualizer';
import VisualizerOptions from '../src/VisualizerOptions';
import {visualizerColorCapabilities} from '../src/visualizerColor';
import {iconLight,linearColor} from '../src/iconLights';
import {visualizerHighlight} from '../src/visualizerHighlight';
beforeEach(()=>{HTMLDialogElement.prototype.showModal=function(){this.open=true;};HTMLDialogElement.prototype.close=function(){this.open=false;};});
afterEach(cleanup);
it('nested Escape closes options without cancelling the player and restores focus',()=>{
 const outerCancel=vi.fn();render(<dialog open onCancel={outerCancel}><VisualizerSettings value={defaultVisualizer} onChange={()=>{}} fallback={false}/></dialog>);
 const trigger=screen.getByRole('button',{name:'Visualizer options'});fireEvent.click(trigger);
 const dialog=screen.getByRole('dialog',{name:'Visualizer'});expect(dialog).toHaveAttribute('open');
 fireEvent(dialog,new Event('cancel',{bubbles:true,cancelable:true}));
 expect(outerCancel).not.toHaveBeenCalled();expect(screen.queryByRole('dialog',{name:'Visualizer'})).toBeNull();expect(document.activeElement).toBe(trigger);
});
it('keeps unknown beat timing explicit and updates lyrics only on the chosen toggle',()=>{
 const change=vi.fn();render(<VisualizerSettings value={{...defaultVisualizer,rotation:'beats'}} onChange={change} fallback/>);fireEvent.click(screen.getByRole('button',{name:'Visualizer options'}));
 expect(screen.getByRole('status')).toHaveTextContent('30 seconds');expect(change).not.toHaveBeenCalled();
 fireEvent.click(screen.getByRole('switch',{name:'Visualizer lyrics'}));expect(change).toHaveBeenLastCalledWith(expect.objectContaining({lyrics:true,rotation:'beats'}));
});
it('offers remembered album colors without changing preset or playback options',()=>{
 const change=vi.fn();render(<VisualizerSettings value={defaultVisualizer} onChange={change} fallback={false}/>);
 fireEvent.click(screen.getByRole('button',{name:'Visualizer options'}));
 const toggle=screen.getByRole('switch',{name:'Album colors'});expect(toggle).not.toBeChecked();
 fireEvent.click(toggle);expect(change).toHaveBeenLastCalledWith({...defaultVisualizer,album_colors:true});
});
it('defaults to showing song names and only enables HDR with display and renderer support',()=>{
 const change=vi.fn(),value={...defaultVisualizer,preset:'moving-icons'};
 render(<VisualizerOptions value={value} onChange={change}/>);
 const title=screen.getByRole('switch',{name:'Song name'});
 expect(title).toBeChecked();
 fireEvent.click(title);
 expect(change).toHaveBeenLastCalledWith({...value,show_song_name:false});
 expect(screen.getByRole('switch',{name:'HDR highlights'})).toBeDisabled();
 expect(visualizerColorCapabilities(()=>false,()=>true)).toEqual({wideGamut:false,hdr:false});
 expect(visualizerColorCapabilities(()=>true,()=>false)).toEqual({wideGamut:false,hdr:false});
 expect(visualizerColorCapabilities(query=>query==='(color-gamut: rec2020)',()=>true)).toEqual({wideGamut:true,hdr:false});
 expect(visualizerColorCapabilities(()=>true,()=>true)).toEqual({wideGamut:true,hdr:'css'});
 expect(visualizerColorCapabilities(()=>true,property=>property==='dynamic-range-limit',true)).toEqual({wideGamut:false,hdr:'gpu'});
});
it.each(['manual','each_song','timed','beats'] as const)('makes beat pulse manual only while preserving saved %s rotation',rotation=>{
 const change=vi.fn(),value={...defaultVisualizer,preset:'beat-pulse',rotation};
 const view=render(<VisualizerOptions value={value} onChange={change} fallback/>),scope=within(view.container);
 expect(scope.getByRole('button',{name:'Preset changes'})).toBeDisabled();
 if(rotation==='timed')expect(scope.getByRole('button',{name:'Timed interval'})).toBeDisabled();
 if(rotation==='beats')expect(scope.getByRole('button',{name:'Beat interval'})).toBeDisabled();
 expect(scope.getByText(/Rotation applies to the other styles/)).toBeVisible();expect(scope.queryByRole('status')).toBeNull();expect(change).not.toHaveBeenCalled();
 fireEvent.click(scope.getByRole('switch',{name:'Beat Sync'}));expect(change).toHaveBeenCalledWith({...value,beat_sync:false});
 view.rerender(<VisualizerOptions value={{...value,preset:'boxes'}} onChange={change}/>);
 expect(scope.getByRole('button',{name:'Preset changes'})).toBeEnabled();
 if(rotation==='timed')expect(scope.getByRole('button',{name:'Timed interval'})).toBeEnabled();
 if(rotation==='beats')expect(scope.getByRole('button',{name:'Beat interval'})).toBeEnabled();
});
it('offers HDR for every visualizer, as soon as the display can show it',()=>{
 const change=vi.fn(),value={...defaultVisualizer,preset:'mucus'};
 const view=render(<VisualizerOptions value={value} onChange={change}/>);
 expect(screen.getByRole('switch',{name:'HDR highlights'})).toBeDisabled();expect(screen.getByText(/HDR needs a display/)).toBeVisible();
 view.unmount();
 vi.stubGlobal('matchMedia',(query:string)=>({matches:query==='(dynamic-range: high)',addEventListener:()=>{},removeEventListener:()=>{}}));
 render(<VisualizerOptions value={value} onChange={change}/>);
 const toggle=screen.getByRole('switch',{name:'HDR highlights'});expect(toggle).toBeEnabled();expect(screen.queryByText(/HDR needs/)).toBeNull();
 fireEvent.click(toggle);expect(change).toHaveBeenLastCalledWith({...value,hdr:true});
 vi.unstubAllGlobals();
});
it('keeps the album hue in the HDR color',()=>{
 const green=visualizerHighlight('#2e7c6e').css.match(/0\.\d{4}/g)!.map(Number),red=visualizerHighlight('#a02020').css.match(/0\.\d{4}/g)!.map(Number);
 expect(green[1]).toBeGreaterThan(green[0]);expect(red[0]).toBeGreaterThan(red[1]);
 expect(visualizerHighlight('not a color')).toEqual(visualizerHighlight(undefined));
 expect(visualizerHighlight('#2e7c6e').css).toMatch(/^color\(rec2100-pq( 0\.\d{4}){3}\)$/);
});
it('lights icons above ordinary white, more on the beat',()=>{
 expect(iconLight(0)).toBeGreaterThan(1);expect(iconLight(1)).toBeCloseTo(3);expect(iconLight(.5)).toBeGreaterThan(iconLight(.2));
 expect(linearColor('rgb(255, 0, 0)')).toEqual([1,0,0]);expect(linearColor('color(srgb 1 0.5 0)')[1]).toBeCloseTo(.214,3);expect(linearColor('')).toEqual([1,1,1]);
});
