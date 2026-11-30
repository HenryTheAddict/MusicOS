import {test,expect} from '@playwright/test';
const move=async(page:any,direction:string)=>page.evaluate(async(d:string)=>{const url='/src/controller.ts',c=await import(url);document.documentElement.dataset.controllerInput='true';return c.focusDirection(d as any);},direction);
test('controller steps between overlapping lyric cues without adding tab stops',async({page})=>{
 await page.goto('/?fixture=1&lyrics=1&lyricsCase=duet');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const lyrics=page.getByRole('region',{name:'Lyrics',exact:true});
 const cues=lyrics.locator('.lyric-line[aria-current=true]');
 await expect(cues).toHaveCount(2);
 await cues.first().focus();
 await move(page,'down');
 await expect(cues.last()).toBeFocused();
 await expect(lyrics.locator('.lyric-line[tabindex="0"]')).toHaveCount(1);
 await move(page,'up');
 await expect(cues.first()).toBeFocused();
 expect(await move(page,'up')).toBe(true);
 await expect(page.locator(':focus')).not.toHaveClass(/\blyric-line\b/);
 await lyrics.locator('.lyric-line').last().focus();
 expect(await move(page,'down')).toBe(true);
 await expect(page.locator(':focus')).not.toHaveClass(/\blyric-line\b/);
});
for(const width of [480,720,1280])test(`controller focus and menus stay inside the window at ${width}px`,async({page})=>{
 await page.setViewportSize({width,height:width===1280?800:480});const errors:string[]=[];page.on('pageerror',e=>errors.push(e.message));await page.goto('/?fixture=1');await page.getByRole('button',{name:'Choose section',exact:true}).waitFor();if(await page.locator('.bottom-navigation').isVisible())await page.getByRole('navigation',{name:'Main navigation'}).getByRole('button',{name:'Library',exact:true}).click();await page.getByRole('button',{name:'Albums',exact:true}).click();await page.getByRole('button',{name:'Open Teacup Parade',exact:true}).waitFor();
 const first=page.getByRole('button',{name:'Open Teacup Parade',exact:true});await first.focus();await move(page,'right');const focused=await page.evaluate(()=>{const e=document.activeElement as HTMLElement,r=e.getBoundingClientRect();return{tag:e.tagName,x:r.x,right:r.right,y:r.y,bottom:r.bottom};});expect(focused.tag).not.toBe('BODY');expect(focused.x).toBeGreaterThanOrEqual(0);expect(focused.right).toBeLessThanOrEqual(width+1);expect(focused.bottom).toBeLessThanOrEqual(width===1280?800:480);
 await page.getByRole('button',{name:'Choose section',exact:true}).focus();await page.evaluate(async()=>{const url='/src/controller.ts',c=await import(url);c.activateControl(document.activeElement as HTMLElement);});await page.getByRole('menu').waitFor();await move(page,'down');expect(await page.evaluate(()=>!!document.activeElement?.closest('[role=menu]'))).toBe(true);await page.evaluate(async()=>{const url='/src/controller.ts',c=await import(url);c.controllerBack(()=>{throw Error('Back escaped the menu');});});await expect(page.getByRole('menu')).not.toBeVisible();await expect(page.getByRole('button',{name:'Choose section',exact:true})).toBeFocused();expect(errors).toEqual([]);
 await page.screenshot({path:`out/linux-appimage-2026-11-04/controller-focus-${width}.png`});
});
test('controller slider steps deliver real input/change events',async({page})=>{await page.goto('/?fixture=1');await page.locator('.app-shell').waitFor();const result=await page.evaluate(async()=>{const url='/src/controller.ts',c=await import(url),range=document.createElement('input');range.type='range';range.min='0';range.max='10';range.step='2';range.value='4';document.querySelector('.app-shell')!.append(range);range.focus();const events:string[]=[];range.oninput=()=>events.push('input');range.onchange=()=>events.push('change');c.focusDirection('right');c.focusDirection('left');const out={value:range.value,events};range.remove();return out;});expect(result).toEqual({value:'4',events:['input','change','input','change']});});

test('controller can switch Settings categories and activate disclosures',async({page})=>{await page.goto('/?fixture=1');await page.getByRole('button',{name:'Choose section',exact:true}).click();await page.getByRole('menuitem',{name:'Settings',exact:true}).click();await page.getByRole('tab',{name:'Appearance',exact:true}).focus();await move(page,'down');await expect(page.getByRole('tab',{name:'Audio',exact:true})).toBeFocused();await expect(page.getByRole('tab',{name:'Audio',exact:true})).toHaveAttribute('aria-selected','true');await page.getByRole('tab',{name:'General',exact:true}).click();await expect(page.locator('.controller-settings')).toBeVisible();await page.locator('.controller-settings summary').focus();await page.keyboard.press('Enter');await expect(page.locator('.controller-settings details')).toHaveAttribute('open','');});
