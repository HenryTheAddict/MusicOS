import {beforeEach,expect,it,vi} from 'vitest';
import {act,renderHook,waitFor} from '@testing-library/react';
const call=vi.hoisted(()=>vi.fn());
vi.mock('../src/bridge',async original=>({...await original<typeof import('../src/bridge')>(),call}));
import {clearTranslations,requestTranslation,systemLanguage,translationProblem,useLyricTranslation} from '../src/lyricTranslation';
import {setTranslatorRunner} from '../src/extensions/store';
const doc=(...lines:string[])=>({version:'1.0',metadata:{title:'',artist:'',album:'',offset_ms:0,instrumental:false},plain:'',lines:lines.map((text,i)=>({text,start_ms:i*1000}))}) as never;
const ready=(lines:string[])=>({state:'ready',source:'es',lines,message:null});
beforeEach(()=>{call.mockReset();clearTranslations();setTranslatorRunner(null);});
it('asks nothing until translation is on, then asks once per song',async()=>{
 call.mockResolvedValue(ready(['Hello']));const song=doc('Hola');
 const {result,rerender}=renderHook(({enabled})=>useLyricTranslation(song,true,{enabled,language:'en',provider:'system'}),{initialProps:{enabled:false}});
 expect(call).not.toHaveBeenCalled();
 rerender({enabled:true});await waitFor(()=>expect(result.current.lines).toEqual(['Hello']));
 rerender({enabled:false});expect(result.current.lines).toEqual([]);
 rerender({enabled:true});await waitFor(()=>expect(result.current.lines).toEqual(['Hello']));
 expect(call).toHaveBeenCalledTimes(1);
});
it('never shows one song’s translation under another',async()=>{
 let finish!:(value:unknown)=>void;
 call.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;})).mockResolvedValueOnce(ready(['Goodbye']));
 const first=doc('Hola'),second=doc('Adiós');
 const {result,rerender}=renderHook(({song})=>useLyricTranslation(song,true,{enabled:true,language:'en',provider:'system'}),{initialProps:{song:first}});
 rerender({song:second});await act(async()=>finish(ready(['Hello'])));
 await waitFor(()=>expect(result.current.lines).toEqual(['Goodbye']));
});
it('sends an extension only what needs translating, then saves the result',async()=>{
 const runner=vi.fn(async()=>['Hello']);setTranslatorRunner(runner);
 call.mockResolvedValueOnce({...ready(['Hola']),state:'ask_extension'}).mockResolvedValueOnce(ready(['Hello','Hello']));
 expect((await requestTranslation(['Hola','Hola'],'en','word-helper')).lines).toEqual(['Hello','Hello']);
 expect(runner).toHaveBeenCalledWith('word-helper',['Hola'],'en');
 expect(call.mock.calls[1][1].request).toMatchObject({action:'store',translated:['Hello']});
});
it('tries again after a missing language, and explains it',async()=>{
 const missing={state:'needs_language',source:'es',lines:[],message:null};call.mockResolvedValue(missing);
 await requestTranslation(['Hola'],'en','system');await requestTranslation(['Hola'],'en','system');
 expect(call).toHaveBeenCalledTimes(2);expect(translationProblem(missing,'en')).toContain('Spanish');
 expect(translationProblem({...missing,state:'same_language'},'en')).toBe('');
});
it('picks a language that can be translated into',()=>{
 expect([systemLanguage('pt-BR'),systemLanguage('zh-TW'),systemLanguage('zh-CN'),systemLanguage('xx')]).toEqual(['pt','zh-Hant','zh-Hans','en']);
});
