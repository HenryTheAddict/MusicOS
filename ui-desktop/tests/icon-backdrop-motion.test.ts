import {describe,expect,it} from 'vitest';
import {iconBackdropMotion} from '../src/iconBackdropMotion';

function scene(){
 const host=document.createElement('div');
 host.innerHTML='<div class="icon-scene-drift"></div><div class="icon-scene-pulse"></div>';
 const pulse=()=>Number(host.querySelector<HTMLElement>('.icon-scene-pulse')!.style.getPropertyValue('--icon-backdrop-pulse'));
 return {motion:iconBackdropMotion(host),pulse};
}

describe('iconBackdropMotion',()=>{
 it('pulses on loudness onsets without a tempo, then relaxes while the level holds',()=>{
  const {motion,pulse}=scene();
  for(let i=0;i<60;i++)motion(.15,0,16);
  const quiet=pulse();
  let peak=0;
  for(let i=0;i<10;i++){motion(.6,0,16);peak=Math.max(peak,pulse());}
  expect(peak).toBeGreaterThan(quiet+.4);
  for(let i=0;i<120;i++)motion(.6,0,16);
  expect(pulse()).toBeLessThan(peak-.25);
 });

 it('pulses on accents in a compressed signal that barely moves',()=>{
  const {motion,pulse}=scene();
  const level=(i:number)=>.55+.01*Math.sin(i*.7);
  for(let i=0;i<400;i++)motion(level(i),0,16);
  let calm=0;
  for(let i=400;i<460;i++){motion(level(i),0,16);calm=Math.max(calm,pulse());}
  let peak=0;
  for(let i=460;i<466;i++){motion(level(i)+.05,0,16);peak=Math.max(peak,pulse());}
  expect(calm).toBeLessThan(.25);
  expect(peak).toBeGreaterThan(calm+.4);
 });

 it('follows the beat and resets when playback stops',()=>{
  const {motion,pulse}=scene();
  for(let i=0;i<60;i++)motion(.5,0,16);
  const between=pulse();
  for(let i=0;i<6;i++)motion(.5,1,16);
  expect(pulse()).toBeGreaterThan(between+.3);
  motion(0,0,0);
  expect(pulse()).toBe(0);
 });
});
