import {expect,test,type Locator} from '@playwright/test';

test('the desktop and expanded rails glide between ticks and snap on transport changes',async({page})=>{
 await page.route('**/src/bridge.ts*',async route=>{
  const response=await route.fetch(),body=await response.text();
  const start=body.indexOf('export async function subscribe('),end=body.indexOf('\n}',start)+2;
  expect(start).toBeGreaterThan(0);
  await route.fulfill({response,body:body.slice(0,start)+`export async function subscribe(event,callback) {
   const receive=e=>callback(e.detail);window.addEventListener('qa:'+event,receive);
   return()=>window.removeEventListener('qa:'+event,receive);
  }`+body.slice(end)});
 });
 await page.setViewportSize({width:480,height:800});
 await page.goto('/?fixture=1&lyrics=timed');
 const bar=page.getByRole('region',{name:'Now playing',exact:true});
 await expect(bar.getByRole('slider',{name:'Playback position'})).toHaveValue('5');
 const tick=(detail:{position:number;is_playing?:boolean;queue_index?:number})=>page.evaluate(async detail=>{
  const {queue_index,...state}=detail;
  const track=queue_index!==undefined?(await (await import('/src/fixtures.ts' as string)).fixtureCall('bootstrap',{})).playback.queue[queue_index]:undefined;
  window.dispatchEvent(new CustomEvent('qa:playback',{detail:track?{...state,queue_index,track}:state}));
 },detail);
 const rail=(surface:Locator)=>surface.locator('.progress-rail > span');
 const samples=(surface:Locator,position:number)=>rail(surface).evaluate(async(fill,position)=>{
  const widths:number[]=[];
  window.dispatchEvent(new CustomEvent('qa:playback',{detail:{position,is_playing:true}}));
  for(let i=0;i<8;i++){
   await new Promise(requestAnimationFrame);
   widths.push(fill.getBoundingClientRect().width/fill.parentElement!.getBoundingClientRect().width);
  }
  return widths;
 },position);
 const assertGlide=async(surface:Locator,position:number)=>{
  // Starting playback redraws the player, which can outlast the glide on a slow
  // machine. Start first, let that finish, then measure an ordinary tick.
  await tick({position:position-1,is_playing:true});
  await page.evaluate(()=>new Promise<void>(resolve=>requestIdleCallback(()=>requestIdleCallback(()=>resolve()))));
  const widths=await samples(surface,position);
  expect(new Set(widths.slice(2)).size).toBeGreaterThan(2);
  expect(widths.at(-1)!).toBeGreaterThan(widths[2]);
 };
 await assertGlide(bar,15);
 await tick({position:20,is_playing:false});
 const slider=bar.getByRole('slider',{name:'Playback position'});
 await expect(slider).toHaveValue('20');
 await slider.press('Home');
 await expect(slider).toHaveValue('0');
 await expect(rail(bar)).toHaveCSS('transform','matrix(0, 0, 0, 1, 0, 0)');
 await bar.getByRole('button',{name:'Open player',exact:true}).click();
 const expanded=page.getByRole('dialog',{name:'Music player',exact:true});
 await expect(expanded).toBeVisible();
 await assertGlide(expanded,30);
 await tick({position:3,is_playing:false,queue_index:1});
 await expect(expanded.getByRole('slider',{name:'Playback position'})).toHaveValue('3');
 await page.emulateMedia({reducedMotion:'reduce'});
 const widths=await samples(expanded,40);
 expect(new Set(widths.slice(2)).size).toBe(1);
 await expect(expanded.getByRole('slider',{name:'Playback position'})).toHaveValue('40');
});
