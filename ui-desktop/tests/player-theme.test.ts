import {expect,test} from 'vitest';
import {themePalette,defaultAppearance,contrast} from '../src/appearance';
import {coverPalette,transportTones} from '../src/playerTheme';
test('two-tone transport follows the design hue and stays readable in both appearances',()=>{
 for(const mode of ['light','dark'] as const){
  const colors=[];
  for(const accent of ['#1e6950','#8d3232','#1b4f9d']){
   const p=themePalette({...defaultAppearance,mode,source:'custom',accent,tint:15},null,false)!;
   const tones=transportTones(p);colors.push(tones);
   expect(contrast(tones.fill,p.background)).toBeGreaterThanOrEqual(4.5);
   expect(contrast(tones.stroke,p.background)).toBeGreaterThanOrEqual(3);
   expect(contrast(tones.fill,tones.stroke)).toBeGreaterThanOrEqual(1.4);
  }
  expect(new Set(colors.map(c=>c.fill)).size).toBe(3);expect(new Set(colors.map(c=>c.stroke)).size).toBe(3);
 }
});
test('extreme custom themes keep a distinct outline and readable fill',()=>{
 for(const mode of ['light','dark'] as const)for(const accent of ['#ffffff','#000000','#00ff00','#ff00ff','#0000ff']){
  const p=themePalette({...defaultAppearance,mode,source:'custom',accent,saturation:150,tint:40},null,false)!;
  const tones=transportTones(p);
  expect(contrast(tones.fill,p.background)).toBeGreaterThanOrEqual(4.5);
  expect(contrast(tones.stroke,p.background)).toBeGreaterThanOrEqual(3);
  expect(tones.fill).not.toBe(tones.stroke);
 }
});
test('cover colors come from the artwork, stay readable, and leave gray covers gray',()=>{
 expect(coverPalette(null)).toBeNull();
 const art=(accent:string,blob:string,swatches?:string[])=>({background:'#ffffff',accent,blob,text:'#12202a',swatches});
 const covers=[art('#20574d','#55937a',['#1a6944','#dea72b','#23589a']),art('#660000','#ff5555'),art('#666600','#ffff66'),art('#000066','#9999ff'),art('#006666','#55ffff',['#ffffff','#000000','#00ffff'])];
 for(const cover of covers){
  const p=coverPalette(cover)!;
  for(const surface of [p.background,p.blob]){expect(contrast(p.text,surface)).toBeGreaterThanOrEqual(5.5);expect(contrast(p.accent,surface)).toBeGreaterThanOrEqual(4.5);}
 }
 expect(new Set(covers.map(cover=>coverPalette(cover)!.background)).size).toBe(covers.length);
 const gray=coverPalette(art('#333333','#cccccc',['#000000','#808080','#ffffff']))!;
 for(const color of [gray.background,gray.blob]){const c=[1,3,5].map(i=>parseInt(color.slice(i,i+2),16));expect(Math.max(...c)-Math.min(...c)).toBeLessThan(14);}
});
