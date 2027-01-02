import {act,renderHook} from '@testing-library/react';
import {afterEach,expect,it,vi} from 'vitest';
import {useLyricGlow} from '../src/useLyricGlow';
afterEach(()=>{vi.unstubAllGlobals();document.body.replaceChildren();});
const mount=(reduced=false)=>{
 vi.stubGlobal('matchMedia',()=>({matches:reduced}));
 const host=document.createElement('div');
 host.innerHTML='<button class="lyric-line" data-current="true"><span class="lyric-word" data-word-start="1000" data-word-end="2000">Hello</span> <span class="lyric-word" data-word-start="2000" data-word-end="2400">world</span></button><button class="lyric-line"><span class="lyric-word" data-word-start="1000" data-word-end="2000">later</span></button>';
 document.body.append(host);
 const words=Array.from(host.querySelectorAll<HTMLElement>('.lyric-word'));
 return {glow:()=>words.map(word=>Number(word.style.getPropertyValue('--glow-strength'))),hook:renderHook(({active})=>useLyricGlow({current:host},active,'song:word',null),{initialProps:{active:true}})};
};
it('lights only the word being sung, never draws a second copy of it, and cleans up',()=>{
 const {glow,hook}=mount();
 act(()=>hook.result.current(1500));
 expect(glow()[0]).toBeGreaterThan(.4);expect(glow().slice(1)).toEqual([0,0]);
 act(()=>hook.result.current(2100));
 expect(glow()[0]).toBeLessThan(.1);expect(glow()[1]).toBeGreaterThan(0);
 expect(document.body.textContent!.match(/Hello/g)).toHaveLength(1);expect(document.querySelectorAll('.lyric-word')).toHaveLength(3);
 hook.rerender({active:false});expect(glow()).toEqual([0,0,0]);
});
it('stays plain with reduced motion',()=>{
 const {glow,hook}=mount(true);act(()=>hook.result.current(1500));expect(glow()).toEqual([0,0,0]);
});
