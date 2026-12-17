import {expect,test} from '@playwright/test';
import {settleAnimations} from './support/ui';

test('playback auto-scroll keeps an upcoming cue blurred under a stationary pointer',async({page})=>{
 await page.route('**/src/bridge.ts*',async route=>{
  const response=await route.fetch(),body=await response.text();
  const start=body.indexOf('export async function subscribe('),end=body.indexOf('\n}',start)+2;
  expect(start).toBeGreaterThan(0);
  await route.fulfill({response,body:body.slice(0,start)+`export async function subscribe(event,callback) {
   const receive=e=>callback(e.detail);window.addEventListener('qa:'+event,receive);
   return()=>window.removeEventListener('qa:'+event,receive);
  }`+body.slice(end)});
 });
 await page.goto('/?fixture=1&lyrics=1&lyricsCase=words');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const lyrics=page.getByRole('region',{name:'Lyrics',exact:true});
 const scroller=lyrics.getByLabel('Song lyrics',{exact:true});
 const cues=scroller.locator('.lyric-line');
 const current=cues.nth(1),next=cues.nth(2),later=cues.nth(3);
 const offset=()=>scroller.evaluate(el=>el.scrollTop);
 await page.mouse.move(10,10);
 await expect(current).toHaveAttribute('aria-current','true');
 await expect(next).toHaveCSS('filter','blur(0.55px)');
 await settleAnimations(page);
 const before=await offset();
 const box=(await next.boundingBox())!;
 const x=box.x+box.width/2,y=box.y+box.height/2;
 await page.mouse.move(x,y);
 await expect(next).toHaveCSS('filter','none');

 await page.evaluate(()=>window.dispatchEvent(new CustomEvent('qa:playback',{detail:{position:10.25,is_playing:true}})));
 await expect(next).toHaveAttribute('aria-current','true');
 await expect.poll(offset).toBeGreaterThan(before);
 await expect(lyrics).toHaveAttribute('data-following','true');
 await expect.poll(()=>later.evaluate(el=>el.matches(':hover'))).toBe(true);
 await expect(later).toHaveCSS('filter','blur(0.55px)');

 await page.mouse.move(x+1,y);
 await expect(later).toHaveCSS('filter','none');
});

for(const width of [480,1280])test(`lyrics keep their reading space when follow is paused at ${width}px`,async({page})=>{
 await page.setViewportSize({width,height:width===480?480:800});
 await page.goto('/?fixture=1&lyrics=1&lyricsCase=words');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();

 const player=page.getByRole('dialog',{name:'Music player'});
 const lyrics=player.getByRole('region',{name:'Lyrics',exact:true});
 const lines=lyrics.getByLabel('Song lyrics',{exact:true});
 const follow=lyrics.getByRole('button',{name:'Follow lyrics',exact:true});
 await expect(lyrics.getByText('Lyrics',{exact:true})).toHaveCount(0);
 await expect(lyrics.locator('.lyric-line[aria-current=true]')).toHaveCount(1);
 await expect(follow).toHaveCount(0);
 await expect.poll(()=>player.evaluate(el=>el.getAnimations().filter(animation=>animation.playState==='running').length)).toBe(0);
 const art=(await player.locator('.expanded-player-art').boundingBox())!;
 const reading=(await lines.boundingBox())!;
 const dock=await player.locator('.expanded-player-dock').boundingBox();
 if(width===480)expect(art.y+art.height).toBeLessThan(reading.y);
 else expect(art.x+art.width).toBeLessThan(reading.x);
 const cues=lines.locator('.lyric-line');
 await expect(cues.nth(2)).toBeInViewport();
 for(const reducedMotion of ['no-preference','reduce'] as const){
  await page.emulateMedia({reducedMotion});
  await expect(cues.nth(0)).toHaveCSS('filter','none');
  await expect(cues.nth(1)).toHaveCSS('filter','none');
  await expect(cues.nth(2)).toBeVisible();
  await expect(cues.nth(3)).toBeVisible();
  await expect(lyrics.getByRole('button',{name:/Carry the sound with you/})).toHaveCount(1);
  await expect(cues.nth(2)).toHaveCSS('filter',reducedMotion==='reduce'?'none':'blur(0.55px)');
  await expect(cues.nth(3)).toHaveCSS('filter',reducedMotion==='reduce'?'none':'blur(1.1px)');
  await expect(cues.nth(0)).toHaveCSS('opacity','0.63');
  await expect(cues.nth(2)).toHaveCSS('opacity','0.63');
 }
 await expect(cues.nth(3)).toHaveCSS('transition-property','none');

 await lines.focus();
 await page.keyboard.press('ArrowDown');
 await expect(follow).toBeVisible();
 await expect(lyrics.getByRole('button',{name:/Carry the sound with you/})).toBeVisible();
 const action=(await follow.boundingBox())!;
 expect(action.height).toBeGreaterThanOrEqual(44);
 expect(action.y).toBeGreaterThanOrEqual(reading.y+reading.height);
 expect(await lines.boundingBox()).toEqual(reading);
 expect(await player.locator('.expanded-player-dock').boundingBox()).toEqual(dock);

 await follow.focus();
 await page.keyboard.press('Enter');
 await expect(lyrics).toHaveAttribute('data-following','true');
 await expect(follow).toHaveCount(0);
 await expect(lines).toBeFocused();
 await expect(cues.nth(3)).toBeVisible();
 await expect(cues.nth(3)).toHaveCSS('filter','none');
});

test('arrow keys reach upcoming lyric cues and Enter and Space seek with one cue tab stop',async({page})=>{
 await page.setViewportSize({width:480,height:480});
 await page.goto('/?fixture=1&lyrics=1&lyricsCase=duplicateCue');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const lyrics=page.getByRole('region',{name:'Lyrics',exact:true});
 const scroller=lyrics.getByLabel('Song lyrics',{exact:true});
 const current=lyrics.getByRole('button',{name:/A little closer to home/});
 const next=lyrics.getByRole('button',{name:/Let the evening unfold/});
 const later=lyrics.getByRole('button',{name:/Carry the sound with you/});
 const tabStop=lyrics.locator('.lyric-line[tabindex="0"]');
 await expect(current).toHaveAttribute('aria-current','true');
 await expect(lyrics).toHaveAttribute('data-following','true');
 await page.mouse.move(10,10);
 await expect(lyrics.locator('.lyric-line')).toHaveCount(4);
 await expect(next).toHaveCSS('filter','blur(0.55px)');
 await expect(later).toHaveCSS('filter','blur(1.1px)');
 await scroller.focus();
 await page.keyboard.press('Tab');
 await expect(current).toBeFocused();
 await expect(tabStop).toHaveCount(1);

 await page.keyboard.press('ArrowDown');
 await expect(next).toBeFocused();
 await scroller.evaluate(el=>{el.scrollTop=0;});
 await expect(later).not.toBeInViewport();
 await page.keyboard.press('ArrowDown');
 await expect(later).toBeFocused();
 await expect(later).toBeInViewport({ratio:.8});
 await expect(later).toHaveAttribute('tabindex','0');
 await expect(tabStop).toHaveCount(1);
 await page.keyboard.press('Enter');
 await expect(later).toHaveAttribute('aria-current','true');
 await expect(lyrics).toHaveAttribute('data-following','true');

 await page.keyboard.press('ArrowUp');
 await expect(next).toBeFocused();
 await page.keyboard.press('Space');
 await expect(next).toHaveAttribute('aria-current','true');
 await expect(lyrics).toHaveAttribute('data-following','true');
});

test('Space toggles playback without seeking after clicking a timed lyric cue',async({page})=>{
 await page.goto('/?fixture=1&lyrics=1');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const player=page.getByRole('dialog',{name:'Music player'});
 const lyrics=player.getByRole('region',{name:'Lyrics',exact:true});
 const cue=lyrics.getByRole('button',{name:/Let the evening unfold/});
 const playPause=player.locator('.expanded-primary-play button');
 const playbackActions=()=>page.evaluate(()=>(window as any).__musicosCalls.filter((call:any)=>call.command==='playback').map((call:any)=>call.args.action.type));
 await expect(playPause).toHaveAttribute('aria-label','Play');
 await cue.click();
 await expect(cue).toBeFocused();
 await expect(cue).toHaveAttribute('aria-current','true');
 const before=await playbackActions();
 expect(before.at(-1)).toBe('seek');

 await page.keyboard.press('Space');
 await expect(playPause).toHaveAttribute('aria-label','Pause');
 expect((await playbackActions()).slice(before.length)).toEqual(['toggle']);
});

test('outward arrow keys keep the first and last cues in place while following',async({page})=>{
 await page.setViewportSize({width:480,height:480});
 await page.emulateMedia({reducedMotion:'reduce'});
 await page.goto('/?fixture=1&lyrics=1');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const lyrics=page.getByRole('region',{name:'Lyrics',exact:true});
 const scroller=lyrics.getByLabel('Song lyrics',{exact:true});
 const cues=scroller.locator('.lyric-line');

 for(const [cue,key] of [[cues.first(),'ArrowUp'],[cues.last(),'ArrowDown']] as const){
  await cue.press('Enter');
  await expect(cue).toHaveAttribute('aria-current','true');
  await settleAnimations(page);
  const before=await scroller.evaluate(el=>({top:el.scrollTop,max:el.scrollHeight-el.clientHeight}));
  expect(key==='ArrowUp'?before.top:before.max-before.top).toBeGreaterThan(0);
  await scroller.evaluate(el=>window.addEventListener('keydown',event=>{
   el.dataset.edgeKeyPrevented=String(event.defaultPrevented);
  },{once:true}));
  await page.keyboard.press(key);
  await settleAnimations(page);
  await expect(scroller).toHaveAttribute('data-edge-key-prevented','true');
  expect(await scroller.evaluate(el=>el.scrollTop)).toBe(before.top);
  await expect(cue).toBeFocused();
  await expect(lyrics).toHaveAttribute('data-following','true');
  await expect(lyrics.getByRole('button',{name:'Follow lyrics',exact:true})).toHaveCount(0);
 }
});

test('timed lyrics show sung, in-progress and upcoming words without changing their layout',async({page})=>{
 await page.route('**/src/fixtures.ts*',async route=>{
  const response=await route.fetch();
  const body=await response.text();
  const original='let player = { ...emptyPlayback };';
  expect(body).toContain(original);
  await route.fulfill({response,body:body.replace(original,'let player = { ...emptyPlayback, track: tracks[0], position: 6.75 };')});
 });
 await page.goto('/?fixture=1&lyricsCase=words');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const lyrics=page.getByRole('region',{name:'Lyrics',exact:true});
 const line=lyrics.locator('.lyric-line[aria-current=true]');
 await expect(line).toHaveText('A little closer to home');
 const words=line.locator('.lyric-word');
 await expect.poll(()=>words.evaluateAll(nodes=>nodes.map(node=>(node as HTMLElement).style.getPropertyValue('--word-progress')))).toEqual(['100%','100%','100%','50%','0%']);
 const inProgress=line.locator('.lyric-word[data-word-active=true]');
 await expect(inProgress).toHaveText('to');
 await expect(inProgress).toHaveAttribute('data-weight-text','to');
 const style=await inProgress.evaluate(el=>{const s=getComputedStyle(el,'::after');return {fill:s.backgroundImage,weight:s.fontWeight,content:s.content,padding:[s.paddingLeft,s.paddingRight].map(parseFloat),insets:[s.left,s.right].map(parseFloat)};});
 expect(style.content).toMatch(/^"to"/);
 const {fill}=style;
 expect(fill).toContain('38%');
 expect(fill).toContain('62%');
 expect(style.padding[0]).toBeGreaterThan(0);
 expect(style.padding).toEqual([style.padding[0],style.padding[0]]);
 expect(style.insets).toEqual(style.padding.map(side=>-side));
 // At 50%, the stop offsets shorten the feather by 12% of the two gutters.
 const stopOffset=style.padding[0]*2*.12;
 const offsets=[...fill.matchAll(/calc\((?:38|62)% ([+-]) ([\d.]+)px\)/g)];
 expect(offsets.map(([,sign])=>sign)).toEqual(['+','-']);
 for(const [,,offset] of offsets)expect(Number(offset)).toBeCloseTo(stopOffset,4);
 expect(style.weight).toBe('500');
 const weights=()=>words.evaluateAll(nodes=>nodes.map(el=>getComputedStyle(el,'::after').fontWeight));
 expect(await weights()).toEqual(['700','700','700','500','300']);
 const bounds=()=>words.evaluateAll(nodes=>nodes.map(el=>{
  const word=el.getBoundingClientRect(),cue=el.closest('.lyric-line')!.getBoundingClientRect();
  return [word.x-cue.x,word.y-cue.y,word.width,word.height];
 }));
 const before=await bounds();
 await page.emulateMedia({reducedMotion:'reduce'});
 await expect(inProgress).toHaveCSS('background-image','none');
 await expect.poll(weights).toEqual(['700','700','700','700','300']);
 expect(await inProgress.evaluate(el=>getComputedStyle(el,'::after').backgroundImage)).toBe('none');
 expect(await bounds()).toEqual(before);
 await expect(line).toHaveAttribute('aria-current','true');
});

test('line timed lyrics keep fixed word geometry as the next cue becomes bold',async({page})=>{
 await page.goto('/?fixture=1&lyrics=1');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const lyrics=page.getByRole('region',{name:'Lyrics',exact:true});
 const next=lyrics.getByRole('button',{name:/Let the evening unfold/});
 const token=next.locator('.lyric-line-ink').first();
 await expect.poll(()=>token.evaluate(el=>getComputedStyle(el,'::after').content)).toMatch(/^"Let"/);
 const weight=()=>token.evaluate(el=>getComputedStyle(el,'::after').fontWeight);
 const width=()=>token.evaluate(el=>el.getBoundingClientRect().width);
 await expect.poll(weight).toBe('300');
 const before=await width();
 expect(await token.evaluate(el=>getComputedStyle(el,'::after').transitionProperty)).toBe('font-weight');
 await next.click();
 await expect(next).toHaveAttribute('aria-current','true');
 await expect.poll(weight).toBe('700');
 expect(await width()).toBe(before);
 await page.emulateMedia({reducedMotion:'reduce'});
 const following=lyrics.getByRole('button',{name:/Carry the sound with you/});
 await following.click();
 await expect(following).toHaveAttribute('aria-current','true');
 expect(await following.locator('.lyric-line-ink').first().evaluate(el=>getComputedStyle(el,'::after').transitionProperty)).toBe('none');
 await expect.poll(weight).toBe('700');
});
