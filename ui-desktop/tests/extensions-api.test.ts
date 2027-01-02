import {beforeEach,describe,expect,it,vi} from 'vitest';
const call=vi.hoisted(()=>vi.fn());
const dialog=vi.hoisted(()=>({open:vi.fn(),save:vi.fn()}));
vi.mock('@tauri-apps/plugin-dialog',()=>dialog);
vi.mock('../src/bridge',async original=>({...await original<typeof import('../src/bridge')>(),call}));
import {answerExtension,forgetExtensionStorage,type ExtensionContext} from '../src/extensions/api';
import {newerVersion,permissionList} from '../src/extensions/types';
import {openExtension} from '../src/extensions/store';
import {transform} from 'sucrase';
const track={id:1,path:'/secret/song.flac',title:'Blue Sky',artist:'Ana',album:'Air',genre:'Pop',year:2020,duration:100,track_number:1,disc_number:1,stable_id:'s',favorited:false,available:true,cover_art_path:'/secret/cover.jpg'};
let run:import('vitest').Mock<ExtensionContext['run']>,context:ExtensionContext;
beforeEach(()=>{call.mockReset();run=vi.fn(async()=>{});context={library:{albums:[],tracks:[track,{...track,id:2,title:'Gone',available:false}]} as never,player:{track,is_playing:true,position:3} as never,run,toast:vi.fn(),close:vi.fn()};forgetExtensionStorage('test');});
const ask=(permissions:never[]|string[],method:string,...args:unknown[])=>answerExtension({id:'test',permissions:permissions as never},method,args,context);
describe('extension requests',()=>{
 it('refuses anything the manifest did not ask for',async()=>{
  for(const method of ['playback.get','playback.next','library.search','lyrics.get'])await expect(ask([],method)).rejects.toThrow('permissions');
  await expect(ask(['playback'],'playback.pause')).rejects.toThrow('playback-control');
  await expect(ask([],'constructor')).rejects.toThrow('musicOS has no');
  expect(run).not.toHaveBeenCalled();expect(call).not.toHaveBeenCalled();
 });
 it('never reveals where files are',async()=>{
  const found=JSON.stringify([await ask(['library'],'library.search','blue ana'),await ask(['library'],'library.songs'),await ask(['playback'],'playback.get')]);
  expect(found).toContain('Blue Sky');expect(found).not.toContain('secret');expect(found).not.toContain('path');
 });
 it('checks playback requests before acting',async()=>{
  await expect(ask(['playback-control'],'playback.seek','x')).rejects.toThrow();
  await expect(ask(['playback-control'],'playback.playSongs',[2])).rejects.toThrow('unavailable');
  await ask(['playback-control'],'playback.play');expect(run).not.toHaveBeenCalled();
  await ask(['playback-control'],'playback.pause');expect(run).toHaveBeenCalledWith({type:'toggle'});
  await ask(['playback-control'],'playback.playSongs',[1],9);expect(run).toHaveBeenLastCalledWith({type:'play',ids:[1],start_index:0,shuffle:false});
 });
 it('saves and opens only files the person picks, for the page in front',async()=>{
  const edits='{"edits":[]}';
  dialog.save.mockResolvedValue('/Users/me/Song.mmod');
  await expect(ask([],'files.save','Song.mmod',edits)).rejects.toThrow('page is open');
  openExtension('test');
  await expect(ask([],'files.save','run.command',edits)).rejects.toThrow('Files can be');
  await expect(ask([],'files.open',['html'])).rejects.toThrow('Files can be');
  expect(dialog.save).not.toHaveBeenCalled();
  call.mockResolvedValue(null);
  expect(await ask([],'files.save','../A/B: Song.mmod',edits)).toBe(true);
  expect(dialog.save.mock.calls[0][0].defaultPath).toBe('_A_B_ Song.mmod');
  expect(call).toHaveBeenLastCalledWith('extension_file',{request:{path:'/Users/me/Song.mmod',text:edits}});
  dialog.open.mockResolvedValue('/Users/me/Song.mmod');call.mockResolvedValue(edits);
  expect(await ask([],'files.open',['mmod'])).toEqual({name:'Song.mmod',text:edits});
  dialog.open.mockResolvedValue(null);expect(await ask([],'files.open',['mmod'])).toBeNull();
  openExtension(null);
 });
 it('only lets song edits through for known songs and sane edits',async()=>{
  const set=(...args:unknown[])=>ask(['song-edits'],'mods.set',...args);
  await expect(ask(['playback-control'],'mods.set',1,{edits:[]})).rejects.toThrow('song-edits');
  call.mockResolvedValueOnce({1:{enabled:false,edits:[{start:1,end:2}]},99:{enabled:true,edits:[]}});
  const listed=await ask(['song-edits'],'mods.list');
  expect(listed).toMatchObject([{song:{id:1,title:'Blue Sky'},enabled:false,edits:[{start:1,end:2}]}]);expect(JSON.stringify(listed)).not.toContain('secret');call.mockReset();
  call.mockResolvedValueOnce([.5,1]);
  expect(await ask(['song-edits'],'mods.beats',1)).toEqual([.5,1]);expect(call).toHaveBeenLastCalledWith('song_mods',{request:{action:'beats',track_id:1}});call.mockReset();
  await expect(ask([],'mods.beats',1)).rejects.toThrow('song-edits');
  await expect(set(99,{edits:[]})).rejects.toThrow('not in the library');
  for(const bad of [null,{},{edits:[{start:1}]},{edits:[{start:1,end:2,stem:5}]}])await expect(set(1,bad)).rejects.toThrow('mods.set');
  expect(call).not.toHaveBeenCalled();
  await set(1,{edits:[{start:1,end:2,stem:'drums',extra:1},{start:4,end:5}]});
  expect(call).toHaveBeenCalledWith('song_mods',{request:{action:'set',track_id:1,mods:{enabled:true,edits:[{start:1,end:2,stem:'drums'},{start:4,end:5}]}}});
 });
 it('keeps values saved close together',async()=>{
  call.mockImplementation(async(_:string,{request}:{request:{action:string}})=>request.action==='storage_read'?{values:{old:1}}:{});
  await Promise.all([ask([],'storage.set','a',1),ask([],'storage.set','b',2)]);
  const writes=call.mock.calls.filter(([,args])=>args.request.action==='storage_write');
  expect(writes.at(-1)![1].request.values).toEqual({old:1,a:1,b:2});
  await ask([],'storage.set','a',null);expect(await ask([],'storage.get','a')).toBeNull();
 });
});
it('describes access and compares versions',()=>{
 expect(permissionList({permissions:['library'],hosts:['api.example.com'],translator:true})).toHaveLength(3);
 expect(newerVersion('1.0.10','1.0.9')).toBe(true);expect(newerVersion('1.0.0','1.0.0')).toBe(false);expect(newerVersion('1.9.0','2.0.0')).toBe(false);
});
it('strips types and leaves modern code alone',()=>{
 const {code}=transform("const a:number=1;const el=document.querySelector<HTMLElement>('x')!;export {};class A{#b=a??2}",{transforms:['typescript'],disableESTransforms:true});
 expect(code).not.toContain('number');expect(code).toContain('??');expect(code).toContain('#b');
});
