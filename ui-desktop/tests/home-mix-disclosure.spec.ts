import {test,expect} from '@playwright/test';
import {chooseSection,openSparklistCreator} from './support/ui';
test('new mix ideas remain visible without saved mixes and preview through the real generation workflow',async({page})=>{
 await page.addInitScript(()=>{localStorage.setItem('musicos-fixture-home-activity',JSON.stringify({frequent:[{id:1,plays:14},{id:13,plays:8}],recent:[1,13]}));});await page.goto('/?fixture=1&sparkReady=1');const ideas=page.locator('.home-new-mixes');await expect(ideas.getByRole('button')).toHaveCount(3);const before=await page.evaluate(()=>localStorage.getItem('musicos-fixture-collections'));await ideas.getByRole('button').first().click();await expect(page.getByRole('region',{name:'Sparklist preview',exact:true})).toBeVisible();expect(await page.evaluate(()=>localStorage.getItem('musicos-fixture-collections'))).toBe(before);expect(await page.evaluate(()=>(window as any).__musicosCalls.filter((c:any)=>c.command==='sparklist'&&c.args?.request?.action==='save').length)).toBe(0);await page.keyboard.press('Escape');await expect(ideas.getByRole('button').first()).toBeFocused();
});
test('missing setup has a visible path and no hidden generation',async({page})=>{
 await page.goto('/?fixture=1');await expect(page.getByRole('heading',{name:'Mix suggestions',exact:true})).toBeVisible();expect(await page.evaluate(()=>(window as any).__musicosCalls.filter((c:any)=>c.command==='sparklist'&&c.args?.request?.action==='preview').length)).toBe(0);await page.locator('.home-new-mixes button').first().click();await expect(page.getByRole('dialog',{name:'Create Sparklist',exact:true})).toBeVisible();await expect(page.getByRole('switch',{name:'Experimental audio Sparklist beta',exact:true})).toBeVisible();
});
test('an unchanged Home mix suggestion previews automatically after setup',async({page})=>{
 await page.goto('/?fixture=1');
 const idea=page.locator('.home-new-mixes').getByRole('button').first();
 const dialog=page.getByRole('dialog',{name:'Create Sparklist',exact:true});
 await idea.click();
 await expect(dialog.getByRole('button',{name:'Clear starting song',exact:true})).toBeVisible();
 await dialog.getByRole('button',{name:'Manage models',exact:true}).click();
 await expect(page.getByRole('tab',{name:'Models',exact:true})).toHaveAttribute('aria-selected','true');
 await page.evaluate(()=>history.replaceState(null,'','?fixture=1&sparkReady=1'));
 await chooseSection(page,'Library');
 await idea.click();
 await expect(dialog.getByRole('region',{name:'Sparklist preview',exact:true})).toBeVisible();
});
test('clearing a resumed Home mix seed prevents preview when analysis finishes',async({page})=>{
 await page.goto('/?fixture=1');
 const idea=page.locator('.home-new-mixes').getByRole('button').first();
 const dialog=page.getByRole('dialog',{name:'Create Sparklist',exact:true});
 await idea.click();
 await dialog.getByRole('button',{name:'Manage models',exact:true}).click();
 await expect(page.getByRole('tab',{name:'Models',exact:true})).toHaveAttribute('aria-selected','true');
 await chooseSection(page,'Library');
 await idea.click();
 await expect(dialog.getByRole('button',{name:'Manage models',exact:true})).toBeVisible();
 await dialog.getByRole('button',{name:'Clear starting song',exact:true}).click();
 await page.evaluate(()=>{
  history.replaceState(null,'','?fixture=1&sparkReady=1');
  window.dispatchEvent(new Event('musicos-audio-rescanned'));
 });
 await expect(dialog.getByRole('button',{name:'Choose for me',exact:true})).toBeEnabled();
 await expect(dialog.getByRole('button',{name:'Preview Sparklist',exact:true})).toBeDisabled();
 expect(await page.evaluate(()=>(window as any).__musicosCalls.filter((c:any)=>c.command==='sparklist'&&c.args?.request?.action==='preview').length)).toBe(0);
});
test('restoring defaults does not start a preview while editing a resumed Home mix',async({page})=>{
 await page.goto('/?fixture=1');
 const idea=page.locator('.home-new-mixes').getByRole('button').first();
 const dialog=page.getByRole('dialog',{name:'Create Sparklist',exact:true});
 await idea.click();
 await dialog.getByRole('button',{name:'Manage models',exact:true}).click();
 await expect(page.getByRole('tab',{name:'Models',exact:true})).toHaveAttribute('aria-selected','true');
 await chooseSection(page,'Library');
 await idea.click();
 await expect(dialog.getByRole('button',{name:'Manage models',exact:true})).toBeVisible();
 const variety=dialog.getByRole('slider',{name:'Variety',exact:true});
 await variety.fill('65');
 await expect(variety).toHaveValue('65');
 await variety.fill('50');
 await page.evaluate(()=>{
  history.replaceState(null,'','?fixture=1&sparkReady=1');
  window.dispatchEvent(new Event('musicos-audio-rescanned'));
 });
 const preview=dialog.getByRole('button',{name:'Preview Sparklist',exact:true});
 await expect(preview).toBeEnabled();
 expect(await page.evaluate(()=>(window as any).__musicosCalls.some((c:any)=>c.command==='sparklist'&&c.args?.request?.action==='preview'))).toBe(false);
 await preview.click();
 await expect(dialog.getByRole('region',{name:'Sparklist preview',exact:true})).toBeVisible();
});
test('the same mix suggestion resumes its draft and Escape discards it',async({page})=>{
 await page.goto('/?fixture=1');
 const idea=page.locator('.home-new-mixes').getByRole('button').first();
 const dialog=page.getByRole('dialog',{name:'Create Sparklist',exact:true});
 const mood=dialog.getByRole('button',{name:'Dreamy',exact:true});
 await idea.click();
 await dialog.getByRole('button',{name:'Clear starting song',exact:true}).click();
 await mood.click();
 await dialog.getByRole('button',{name:'Manage models',exact:true}).click();
 await expect(page.getByRole('tab',{name:'Models',exact:true})).toHaveAttribute('aria-selected','true');
 await page.evaluate(()=>history.replaceState(null,'','?fixture=1&sparkReady=1'));
 await page.getByRole('button',{name:'Choose section',exact:true}).click();
 await page.getByRole('menuitem',{name:'Library',exact:true}).click();
 await idea.click();
 await expect(dialog.getByRole('button',{name:'Select song',exact:true})).toBeVisible();
 await expect(mood).toHaveAttribute('aria-pressed','true');
 await expect(dialog.getByRole('button',{name:'Preview Sparklist',exact:true})).toBeEnabled();
 await expect(dialog.getByRole('region',{name:'Sparklist preview',exact:true})).toBeHidden();
 await page.keyboard.press('Escape');
 await expect(dialog).toHaveCount(0);
 await openSparklistCreator(page);
 await expect(mood).toHaveAttribute('aria-pressed','false');
});
for(const width of [720,1280])test(`compact description beside controls and full text remains readable ${width}`,async({page})=>{
 await page.setViewportSize({width,height:width===720?480:800});await page.goto('/?fixture=1&contributors=10');await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();const about=page.locator('.album-footer>.album-description');await expect(about).toBeVisible();const p=about.locator(':scope>p');expect(await p.evaluate(n=>n.clientHeight)).toBeLessThanOrEqual(40);const a=(await about.boundingBox())!,b=(await page.locator('.album-copy .collection-actions').boundingBox())!;expect(a.x+a.width<=b.x+1||a.y+a.height<=b.y+1||b.y+b.height<=a.y+1).toBe(true);await about.getByRole('button',{name:'Read more',exact:true}).click();const dialog=page.getByRole('dialog',{name:'About this album',exact:true});await expect(dialog).toBeVisible();await expect(dialog.locator('p')).toContainText('clockwork jellyfish');await page.keyboard.press('Escape');await expect(about.getByRole('button',{name:'Read more',exact:true})).toBeFocused();await page.screenshot({path:`out/rebuild-qa/compact-description-${width}.png`});
});
test('artist browsing has no duplicate search bar, and pointer menus keep their position while closing',async({page})=>{
 await page.addInitScript(()=>{const play=Animation.prototype.play;Animation.prototype.play=function(){if(this.id.startsWith('menu-')){this.pause();return;}play.call(this);};});await page.goto('/?fixture=1');await page.getByRole('button',{name:'Artists',exact:true}).click();await expect(page.locator('.library-toolbar .library-search-action')).toHaveCount(0);await page.locator('.collection-card').first().getByRole('button',{name:/Open/}).click({button:'right'});const menu=page.locator('.menu-panel');await expect(menu).toBeVisible();await expect.poll(()=>menu.evaluate(el=>el.getAnimations({subtree:true}).some(a=>a.id==='menu-surface'))).toBe(true);await menu.evaluate(el=>el.getAnimations({subtree:true}).forEach(a=>a.currentTime=70));const before=(await menu.boundingBox())!;await page.keyboard.press('Escape');await expect(menu).toHaveAttribute('aria-hidden','true');const during=(await menu.boundingBox())!;expect(Math.abs(during.x-before.x)).toBeLessThanOrEqual(1);expect(Math.abs(during.y-before.y)).toBeLessThanOrEqual(1);await menu.evaluate(el=>el.getAnimations({subtree:true}).forEach(a=>a.finish()));await expect(menu).toBeHidden();
});
test('album header and new mix ideas fit every scale, size and theme',async({page})=>{
 test.setTimeout(120000);
 await page.addInitScript(()=>{const q=new URLSearchParams(location.search);localStorage.setItem('musicos-fixture-preferences',JSON.stringify({interface_percent:Number(q.get('scale')),appearance:{mode:q.get('mode'),source:q.get('source'),accent:'#ff00ff',saturation:150,tint:30}}));});
 for(const scale of [80,100,125,150])for(const width of [720,1280])for(const [mode,source] of [['light','blue'],['light','artwork'],['dark','blue'],['dark','artwork'],['dark','custom']]){
  await page.setViewportSize({width,height:width===720?480:800});await page.goto(`/?fixture=1&contributors=10&scale=${scale}&mode=${mode}&source=${source}`);await page.locator('.sidebar-home').click();await expect(page.locator('.home-new-mixes')).toBeVisible();expect(await page.locator('.home-new-mixes').evaluate(el=>el.scrollWidth-el.clientWidth)).toBeLessThan(2);await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();const footer=page.locator('.album-footer');await expect(footer).toBeVisible();expect(await footer.evaluate(el=>el.scrollWidth-el.clientWidth)).toBeLessThan(2);expect(await page.locator('.page-scroll').evaluate(el=>el.scrollWidth-el.clientWidth)).toBeLessThan(2);
 }
});
