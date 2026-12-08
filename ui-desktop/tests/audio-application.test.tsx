import {act,cleanup,fireEvent,render,screen} from '@testing-library/react';
import {afterEach,expect,test,vi} from 'vitest';
import QuickAudio from '../src/QuickAudio';
import {emptyPlayback,defaultPreferences} from '../src/bridge';
vi.mock('../src/bridge',async()=>{const original=await vi.importActual<typeof import('../src/bridge')>('../src/bridge');return {...original,call:vi.fn().mockResolvedValue(null)};});
afterEach(()=>{cleanup();vi.useRealTimers();});
test('unconfirmed audio settings expose a retry and clear after mixer acknowledgement',()=>{
 vi.useFakeTimers();HTMLElement.prototype.showPopover=vi.fn();HTMLElement.prototype.hidePopover=vi.fn();
 const prefs={...defaultPreferences,listening:{bands:3 as const,gains3:[0,0,0],gains8:Array(8).fill(0),eq_headroom:false,speed:1,pitch:0,linked:true,reverb:0.45,reverb_depth:.5}},onChange=vi.fn();
 const props={player:{...emptyPlayback,listening_applied:false,applied_reverb:0},preferences:prefs,onChange,onVolume:vi.fn(),error:''};const view=render(<QuickAudio {...props}/>);
 act(()=>{window.dispatchEvent(new CustomEvent('musicos-quick-audio',{detail:{anchor:document.createElement('button'),track:null}}));vi.advanceTimersByTime(2600);});expect(screen.getByRole('alert',{hidden:true})).toHaveTextContent('Playback has not confirmed');fireEvent.click(screen.getByRole('button',{name:'Retry audio controls',hidden:true}));expect(onChange).toHaveBeenCalledWith(prefs);
 view.rerender(<QuickAudio {...props} player={{...props.player,listening_applied:true,applied_reverb:0.45}}/>);expect(screen.queryByRole('alert',{hidden:true})).not.toBeInTheDocument();
});

test('stem controls explain fallback, render progress, and a failed render',()=>{
 const preferences={...defaultPreferences,listening:{bands:3 as const,gains3:[0,0,0],gains8:Array(8).fill(0),eq_headroom:false,speed:1,pitch:0,linked:true,stems:'vocals' as const}};
 const props={player:emptyPlayback,preferences,onChange:vi.fn(),onVolume:vi.fn(),error:''};
 const view=render(<QuickAudio {...props} player={{...emptyPlayback,stem_render:{state:'unavailable',reason:'Install the selected stem model in Settings → Models.'}}}/>);
 expect(screen.getByText('Install the selected stem model in Settings → Models.')).toBeInTheDocument();
 view.rerender(<QuickAudio {...props} player={{...emptyPlayback,stem_render:{state:'rendering',seconds:12}}}/>);
 expect(screen.getByText('Quick · AI rendered 12s')).toBeInTheDocument();
 expect(screen.getByText(/Pause to let AI finish/)).toBeInTheDocument();
 view.rerender(<QuickAudio {...props} player={{...emptyPlayback,stem_render:{state:'failed',reason:'The AI stem model could not be loaded.'}}}/>);
 expect(screen.getByText(/could not be loaded.*select a stem to retry/)).toBeInTheDocument();
 view.rerender(<QuickAudio {...props} player={{...emptyPlayback,ai_stems_active:true,stem_render:{state:'ready'}}}/>);
 expect(screen.getByText('AI separation')).toBeInTheDocument();
 expect(screen.queryByText(/select a stem to retry/)).not.toBeInTheDocument();
});
