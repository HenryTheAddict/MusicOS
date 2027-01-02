import {act,cleanup,fireEvent,render,screen} from '@testing-library/react';
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {pressScale,usePressMotion} from '../src/pressMotion';

const animate=vi.fn();
function Page(){usePressMotion();return <div><button><span>Play</span></button><button disabled>Off</button><p>Text</p></div>;}
beforeEach(()=>{
 animate.mockReset().mockReturnValue({cancel:vi.fn()});
 HTMLElement.prototype.animate=animate;
 vi.stubGlobal('matchMedia',()=>({matches:false,addEventListener:()=>{},removeEventListener:()=>{}}));
});
afterEach(()=>{cleanup();vi.unstubAllGlobals();Reflect.deleteProperty(HTMLElement.prototype,'animate');});
it('moves small controls and wide rows by a similar few pixels',()=>{
 expect(pressScale(20,20)).toBe(.88);expect(pressScale(100,40)).toBeCloseTo(.95);expect(pressScale(900,60)).toBe(.985);
});
it('presses once, then settles even when the click is quick or ends elsewhere',()=>{
 render(<Page/>);
 fireEvent.pointerDown(screen.getByText('Play'),{button:0});
 expect(animate).toHaveBeenCalledTimes(1);expect(animate.mock.instances[0]).toBe(screen.getByRole('button',{name:'Play'}));
 const press=animate.mock.results[0].value;
 fireEvent.pointerUp(document.body);
 expect(animate).toHaveBeenCalledTimes(2);expect(animate.mock.calls[1][0].at(-1)).toEqual({scale:1});expect(press.cancel).toHaveBeenCalledOnce();
 fireEvent.pointerUp(document.body);expect(animate).toHaveBeenCalledTimes(2);
});
it('leaves text, disabled controls, other buttons and reduced motion alone',()=>{
 render(<Page/>);
 fireEvent.pointerDown(screen.getByText('Text'),{button:0});
 fireEvent.pointerDown(screen.getByRole('button',{name:'Off'}),{button:0});
 fireEvent.pointerDown(screen.getByText('Play'),{button:2});
 act(()=>vi.stubGlobal('matchMedia',()=>({matches:true})));
 fireEvent.pointerDown(screen.getByText('Play'),{button:0});
 expect(animate).not.toHaveBeenCalled();
});
