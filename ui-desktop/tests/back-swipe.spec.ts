import {test,expect,type Page} from '@playwright/test';
test.use({browserName:'webkit'});
async function phase(page:any,value:number){await page.evaluate((value:number)=>window.dispatchEvent(new CustomEvent('musicos-trackpad-phase',{detail:value})),value);}
async function pauseGestureClock(page:Page){
 const now=Date.now();
 await page.clock.install({time:now});
 await page.clock.pauseAt(now+1000);
}
test('page tracks fingers, releases once, and suppresses trailing momentum',async({page})=>{await page.goto('/?fixture=1');await page.getByRole('button',{name:'Albums',exact:true}).click();await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();const detail=page.locator('.album-detail h1');await detail.hover();await phase(page,1);await page.mouse.wheel(-80,0);await expect(page.locator('.back-page-preview')).toHaveCount(1);await expect(page.locator('.back-page-preview')).toHaveCSS('transform','none');await expect(page.locator('#library-content')).toHaveAttribute('data-swiping','true');expect(await page.locator('#library-content').evaluate(e=>getComputedStyle(e).transform)).not.toBe('none');await page.mouse.wheel(-220,0);await phase(page,2);await phase(page,4);await expect(page.locator('#library-content .collection-grid')).toBeVisible();await expect(page.locator('.app-shell .album-detail')).toHaveCount(0);await expect(page.locator('.back-page-preview')).toHaveCount(0);await page.mouse.wheel(-400,0);await expect(page.locator('#library-content .collection-grid')).toBeVisible();expect(await page.evaluate(()=>(window as any).__musicosCalls.filter((r:any)=>r.command==='playback').length)).toBe(0);});
test('reversal, vertical intent, modal menus and reduced motion retain behavior',async({page})=>{await page.goto('/?fixture=1');await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();const detail=page.locator('.album-detail h1');await detail.hover();await page.mouse.wheel(-20,100);await page.waitForTimeout(100);await expect(detail).toBeVisible();await phase(page,1);await page.mouse.wheel(-80,0);await page.mouse.wheel(70,0);await phase(page,2);await expect(page.locator('.back-page-preview')).toHaveCount(0);await expect(detail).toBeVisible();await page.getByRole('button',{name:'More library views'}).click();await page.getByRole('menuitem',{name:'Playlists',exact:true}).hover();await page.mouse.wheel(-400,0);await expect(page.getByRole('menu')).toBeVisible();await page.keyboard.press('Escape');await page.emulateMedia({reducedMotion:'reduce'});await detail.hover();await phase(page,1);await page.mouse.wheel(-400,0);await phase(page,2);await expect(page.locator('.personal-home')).toBeVisible();await expect(page.locator('.back-page-preview')).toHaveCount(0);});
test('full-distance release hands over immediately with no second transition or retained preview',async({page})=>{
 await page.goto('/?fixture=1');await page.getByRole('button',{name:'Albums',exact:true}).click();await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();await page.locator('.album-detail h1').hover();await phase(page,1);await page.mouse.wheel(-1400,0);await phase(page,2);await expect(page.locator('#library-content .collection-grid')).toBeVisible();await expect(page.locator('.back-page-preview')).toHaveCount(0);expect(await page.locator('#library-content').evaluate(e=>e.getAnimations({subtree:true}).filter(a=>/interactive-back|content-change|page-navigation/.test(a.id)).length)).toBe(0);await phase(page,4);await page.mouse.wheel(-400,0);await expect(page.locator('#library-content .collection-grid')).toBeVisible();
});
test('a short fast flick survives the zero-distance finger-release event',async({page})=>{
 await page.goto('/?fixture=1');await page.getByRole('button',{name:'Albums',exact:true}).click();await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();await page.locator('.album-detail h1').hover();
 await pauseGestureClock(page);
 await page.locator('#library-content').evaluate(node=>{window.dispatchEvent(new CustomEvent('musicos-trackpad-phase',{detail:1}));node.dispatchEvent(new WheelEvent('wheel',{deltaX:-90,deltaY:0,bubbles:true,cancelable:true}));node.dispatchEvent(new WheelEvent('wheel',{deltaX:0,deltaY:0,bubbles:true,cancelable:true}));window.dispatchEvent(new CustomEvent('musicos-trackpad-phase',{detail:2}));});
 await page.clock.fastForward(160);
 await expect(page.locator('#library-content .collection-grid')).toBeVisible();
 await page.clock.resume();
 await expect(page.locator('.back-page-preview')).toHaveCount(0);
});
test('momentum onset preserves the lift time for a short flick',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Albums',exact:true}).click();
 await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await pauseGestureClock(page);
 const target=page.locator('#library-content');
 const wheel=(deltaX:number)=>target.evaluate((node,deltaX)=>node.dispatchEvent(new WheelEvent('wheel',{deltaX,bubbles:true,cancelable:true})),deltaX);
 await phase(page,1);
 await wheel(-16);
 await page.clock.runFor(92);
 await wheel(-44);
 await phase(page,2);
 await page.clock.runFor(12);
 await phase(page,4);
 await wheel(-1);
 await page.clock.runFor(24);
 await page.clock.resume();
 await expect(target.locator('.collection-grid')).toBeVisible();
 await expect(page.locator('.back-page-preview')).toHaveCount(0);
});
test('artwork and fade follow finger distance and retract without a second transfer',async({page})=>{
 await page.goto('/?fixture=1');await page.getByRole('button',{name:'Albums',exact:true}).click();await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();await expect(page.locator('.album-cover-transfer')).toHaveCount(0,{timeout:2000});
 const id=await page.locator('.album-detail').getAttribute('data-album-id');const source=(await page.locator('.album-artwork-stage .cover').boundingBox())!;await page.locator('.album-detail h1').hover();await phase(page,1);await page.mouse.wheel(-120,0);const cover=page.locator('.swipe-cover-transfer');await expect(cover).toHaveCount(1);
 const at=await page.locator('#library-content').evaluate(n=>({distance:new DOMMatrixReadOnly(getComputedStyle(n).transform).m41,width:n.getBoundingClientRect().width,opacity:Number(getComputedStyle(n).opacity)}));
 const target=await page.locator(`.back-page-preview [data-collection-id="${id}"] .card-artwork`).boundingBox();expect(target).not.toBeNull();
 const shown=(await cover.boundingBox())!,p=at.distance/at.width;expect(Math.abs(shown.x-(source.x+(target!.x-source.x)*p))).toBeLessThan(2);expect(at.opacity).toBe(1);
 await page.mouse.wheel(-120,0);const further=(await cover.boundingBox())!;expect(Math.abs(further.x-shown.x)+Math.abs(further.y-shown.y)).toBeGreaterThan(1);await phase(page,3);await expect(cover).toHaveCount(0);await expect(page.locator('.album-detail')).toBeVisible();await expect(page.locator('#library-content')).toHaveCSS('opacity','1');
 await phase(page,1);await page.mouse.wheel(-1400,0);await phase(page,2);await expect(page.locator('#library-content .collection-grid')).toBeVisible();await expect(page.locator('.swipe-cover-transfer,.album-cover-transfer,.back-page-preview')).toHaveCount(0);expect(await page.evaluate(()=>document.getAnimations().filter(a=>a.id.startsWith('interactive-back')).length)).toBe(0);
});


test('Back keeps one live toolbar and restores the grid without shifting it',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Albums',exact:true}).click();
 const initialTop=(await page.locator('#library-content').boundingBox())!.y;
 await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await expect(page.locator('.album-cover-transfer')).toHaveCount(0);
 await page.locator('.album-detail h1').hover();
 await phase(page,1);
 await page.mouse.wheel(-150,0);
 await expect(page.locator('.back-page-preview')).toHaveCount(1);
 await expect(page.locator('.back-swipe-bar')).toHaveCount(0);
 await expect(page.locator('#library-content')).toHaveCSS('opacity','1');
 expect((await page.locator('.back-page-preview .page-scroll').boundingBox())!.y).toBeCloseTo(initialTop,0);
 await page.mouse.wheel(-1400,0);
 await phase(page,2);
 await expect(page.locator('.back-page-preview,.swipe-cover-transfer')).toHaveCount(0);
 await expect(page.getByRole('button',{name:'Filter',exact:true})).toBeVisible();
 expect((await page.locator('#library-content').boundingBox())!.y).toBeCloseTo(initialTop,0);
});

test('partway through release, the next swipe picks up the page fade and cover without jumping',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Albums',exact:true}).click();
 await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await expect(page.locator('.album-cover-transfer')).toHaveCount(0);
 const scroller=page.locator('#library-content');
 const shot=await scroller.evaluate(node=>{
  const read=()=>({
   x:new DOMMatrixReadOnly(getComputedStyle(node).transform).m41,
   opacity:Number(getComputedStyle(node.querySelector('.page-content')!).opacity),
   artworkX:document.querySelector('.swipe-cover-transfer')!.getBoundingClientRect().x,
  });
  const phase=(detail:number)=>window.dispatchEvent(new CustomEvent('musicos-trackpad-phase',{detail}));
  const width=node.getBoundingClientRect().width;
  phase(1);
  node.dispatchEvent(new WheelEvent('wheel',{deltaX:-width*.32,bubbles:true,cancelable:true}));
  const drag=read();
  phase(3);
  document.getAnimations().filter(a=>a.id.startsWith('interactive-back')&&a.id.endsWith('finish')).forEach(a=>{
   a.pause();a.currentTime=Number(a.effect!.getTiming().duration)/2;
  });
  const release=read();
  phase(1);
  const regrab=read();
  phase(3);
  return {drag,release,regrab,width};
 });
 expect(shot.drag.opacity).toBeCloseTo(.68,2);
 expect(shot.release.x).toBeGreaterThan(0);
 expect(shot.release.x).toBeLessThan(shot.drag.x);
 expect(shot.release.opacity).toBeCloseTo(1-shot.release.x/shot.width,2);
 expect(shot.regrab.x).toBeCloseTo(shot.release.x,1);
 expect(shot.regrab.artworkX).toBeCloseTo(shot.release.artworkX,1);
 expect(shot.regrab.opacity).toBeCloseTo(shot.release.opacity,2);
 await expect(scroller.locator('.page-content')).toHaveCSS('opacity','1');
 await expect(page.locator('.back-page-preview,.swipe-cover-transfer')).toHaveCount(0);
 await expect(scroller.locator('.album-detail')).toBeVisible();
});

test('crossing the swipe origin retracts the painted page and artwork together',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Albums',exact:true}).click();
 await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await expect(page.locator('.album-cover-transfer')).toHaveCount(0);
 const scroller=page.locator('#library-content');
 const frames=await scroller.evaluate(node=>{
  const wheel=(deltaX:number)=>node.dispatchEvent(new WheelEvent('wheel',{deltaX,bubbles:true,cancelable:true}));
  const read=()=>{
   const cover=document.querySelector('.swipe-cover-transfer');
   return {x:new DOMMatrixReadOnly(getComputedStyle(node).transform).m41,opacity:Number(getComputedStyle(node.querySelector('.page-content')!).opacity),cover:cover?.getBoundingClientRect().x??null};
  };
  window.dispatchEvent(new CustomEvent('musicos-trackpad-phase',{detail:1}));
  const width=node.getBoundingClientRect().width;
  wheel(-width*.24);
  const drag=read();
  wheel(width*.30);
  const retract=document.getAnimations().filter(a=>a.id.startsWith('interactive-back')&&a.id.endsWith('finish'));
  retract.forEach(a=>{a.pause();a.currentTime=0;});
  const start=read();
  retract.forEach(a=>{a.currentTime=70;});
  const halfway=read();
  retract.forEach(a=>a.finish());
  return {drag,start,halfway};
 });
 expect(frames.drag.x).toBeGreaterThan(0);
 expect(frames.drag.cover).not.toBeNull();
 expect(frames.start.x).toBeCloseTo(frames.drag.x,1);
 expect(frames.start.opacity).toBeCloseTo(frames.drag.opacity,2);
 expect(frames.start.cover).toBeCloseTo(frames.drag.cover!,1);
 expect(frames.halfway.x).toBeGreaterThan(0);
 expect(frames.halfway.x).toBeLessThan(frames.start.x);
 expect(frames.halfway.opacity).toBeGreaterThan(frames.start.opacity);
 await expect(page.locator('.back-page-preview,.swipe-cover-transfer')).toHaveCount(0);
 await expect(scroller.locator('.album-detail')).toBeVisible();
});

test('final WebKit sample can arrive after phase end and resized pages still preview',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Albums',exact:true}).click();
 await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await page.evaluate(()=>window.addEventListener('resize',()=>{
  document.documentElement.dataset.testViewport=`${window.innerWidth}x${window.innerHeight}`;
 },{once:true}));
 await page.setViewportSize({width:840,height:530});
 await expect(page.locator('html')).toHaveAttribute('data-test-viewport','840x530');
 const target=page.locator('#library-content');
 const previewCount=await target.evaluate(node=>{
  window.dispatchEvent(new CustomEvent('musicos-trackpad-phase',{detail:1}));
  node.dispatchEvent(new WheelEvent('wheel',{deltaX:-35,bubbles:true,cancelable:true}));
  const previewCount=document.querySelectorAll('.back-page-preview').length;
  window.dispatchEvent(new CustomEvent('musicos-trackpad-phase',{detail:2}));
  node.dispatchEvent(new WheelEvent('wheel',{deltaX:-440,bubbles:true,cancelable:true}));
  return previewCount;
 });
 expect(previewCount).toBe(1);
 await expect(target.locator('.collection-grid')).toBeVisible();
 await expect(page.locator('.back-page-preview')).toHaveCount(0);
});

test('Back holds the landed artwork while the live tile is still a placeholder',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Albums',exact:true}).click();
 await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await expect(page.locator('.album-cover-transfer')).toHaveCount(0);
 const source=page.locator('.album-artwork-stage img.cover:not(.placeholder)');
 await expect.poll(()=>source.evaluate((img:HTMLImageElement)=>img.complete&&img.naturalWidth>0)).toBe(true);
 const id=await page.locator('.album-detail').getAttribute('data-album-id');
 await page.evaluate(id=>{
  const column=document.querySelector('.content-column')!;
  const observer=new MutationObserver(()=>{
   if(column.getAttribute('data-back-swipe')!=='handoff')return;
   const live=column.querySelector<HTMLImageElement>(`#library-content [data-collection-id="${CSS.escape(id!)}"] img.cover`);
   if(!live)return;
   observer.disconnect();
   live.classList.add('placeholder');
   (window as any).releaseLiveCover=()=>live.classList.remove('placeholder');
  });
  observer.observe(column,{attributes:true,attributeFilter:['data-back-swipe']});
 },id);
 await page.locator('.album-detail h1').hover();
 await pauseGestureClock(page);
 await phase(page,1);
 await page.mouse.wheel(-1400,0);
 await expect(page.locator('.swipe-cover-transfer')).toHaveCount(1);
 await phase(page,2);
 await page.clock.runFor(24);
 const handoff=page.locator('.content-column[data-back-swipe="handoff"]');
 await expect(handoff).toHaveCount(1);
 await page.clock.runFor(48);
 const result=await page.evaluate(()=>{
  const kept=!!document.querySelector('.swipe-cover-transfer');
  (window as any).releaseLiveCover();
  return kept;
 });
 expect(result).toBe(true);
 await page.clock.resume();
 await expect(page.locator('.swipe-cover-transfer,.back-page-preview')).toHaveCount(0);
});
