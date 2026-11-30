import {act,cleanup,fireEvent,render,within} from '@testing-library/react';
import {afterEach,expect,test,vi} from 'vitest';
const bridge=vi.hoisted(()=>({call:vi.fn()}));
vi.mock('../src/bridge',()=>({call:bridge.call,errorText:String,native:true}));
vi.mock('../src/components',()=>({Icon:()=>null}));
import DepthSetup from '../src/DepthSetup';
import {KeepView} from '../src/ViewScope';
import {invalidateDisplay} from '../src/displayData';
const status={ready:true,supported:true,running:false,downloaded:0,total:100,error:null};
afterEach(()=>{cleanup();invalidateDisplay();bridge.call.mockReset();vi.useRealTimers();});
test('idle and hidden artwork setup do not keep requesting status',async()=>{
 vi.useFakeTimers();bridge.call.mockResolvedValue(status);
 const view=render(<KeepView active><DepthSetup selected="f32" onSelect={()=>{}}/></KeepView>);
 await act(async()=>{});expect(bridge.call).toHaveBeenCalledTimes(1);
 await act(async()=>vi.advanceTimersByTimeAsync(10000));expect(bridge.call).toHaveBeenCalledTimes(1);
 view.rerender(<KeepView active={false}><DepthSetup selected="f32" onSelect={()=>{}}/></KeepView>);
 await act(async()=>vi.advanceTimersByTimeAsync(10000));expect(bridge.call).toHaveBeenCalledTimes(1);
 view.rerender(<KeepView active><DepthSetup selected="f32" onSelect={()=>{}}/></KeepView>);
 await act(async()=>{});expect(bridge.call).toHaveBeenCalledTimes(2);
});
test('visible download refreshes until completion and then stops',async()=>{
 vi.useFakeTimers();bridge.call.mockResolvedValueOnce({...status,ready:false,running:true}).mockResolvedValue(status);
 render(<DepthSetup selected="f32" onSelect={()=>{}}/>);await act(async()=>{});
 await act(async()=>vi.advanceTimersByTimeAsync(1500));expect(bridge.call).toHaveBeenCalledTimes(2);
 await act(async()=>vi.advanceTimersByTimeAsync(10000));expect(bridge.call).toHaveBeenCalledTimes(2);
});
test('browsing a missing model does not select it; only an installed variant can be used',async()=>{
 const select=vi.fn();
 bridge.call.mockImplementation(async(_command,{action,variant})=>action==='install'?
  {...status,ready:false,running:true}:variant==='f32'?status:{...status,ready:false});
 const query=within(render(<DepthSetup selected="f32" onSelect={select}/>).container);
 await query.findByText('Installed');
 fireEvent.click(query.getByRole('button',{name:'F16 · 49.8 MB'}));
 await query.findByText('Not installed');
 expect(query.queryByRole('button',{name:'Use F16 for artwork'})).toBeNull();
 expect(select).not.toHaveBeenCalled();
 bridge.call.mockImplementation(async(_command,{action})=>action==='install'?{...status,running:true,ready:false}:status);
 fireEvent.click(query.getByRole('button',{name:'Download depth model'}));
 await query.findByText('Installed');
 expect(bridge.call).toHaveBeenCalledWith('depth_setup',{action:'install',variant:'f16'});
 fireEvent.click(query.getByRole('button',{name:'Use F16 for artwork'}));
 expect(select).toHaveBeenCalledWith('f16');
});
test('a failed download leaves the viewed variant available for retry',async()=>{
 bridge.call.mockResolvedValueOnce({...status,ready:false}).mockRejectedValueOnce(Error('Download failed'));
 const query=within(render(<DepthSetup selected="f16" onSelect={vi.fn()}/>).container);
 fireEvent.click(await query.findByRole('button',{name:'Download depth model'}));
 expect(await query.findByRole('alert')).toHaveTextContent('Download failed');
 expect(query.getByRole('button',{name:'Download depth model'})).toBeEnabled();
});
