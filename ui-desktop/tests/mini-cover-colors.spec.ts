import {test,expect,type Page} from '@playwright/test';
import {chooseSection} from './support/ui';
const shots='out/rebuild-qa/mini-cover-colors';
async function openMini(page:Page,preferences:object){
 await page.addInitScript(p=>localStorage.setItem('musicos-fixture-preferences',JSON.stringify(p)),preferences);
 await page.goto('/?fixture=1');await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await page.locator('[data-track-id="1"]').hover();await page.locator('[data-track-id="1"] .row-play').click();
 await page.getByRole('button',{name:'musicOS actions',exact:true}).click();await page.getByRole('menuitem',{name:'Mini Player',exact:true}).click();
 return page.locator('.mini-shell>.mini-player');
}
const sizes={standard:{width:244,height:320},compact:{width:220,height:120},wide:{width:320,height:120}} as const;
for(const mode of ['light','dark'] as const)for(const density of ['standard','compact','wide'] as const)test(`cover colors change only color: ${mode} ${density}`,async({page,context})=>{
 const base={mini_player_density:density,appearance:{mode,source:'blue',accent:'#0064df',saturation:100,tint:15}};
 const other=await context.newPage();
 const boxes=[];
 for(const [target,on] of [[page,true],[other,false]] as const){
  const mini=await openMini(target,{...base,mini_player_cover_colors:on});await target.setViewportSize(sizes[density]);await target.waitForTimeout(500);
  if(on)await expect(mini).toHaveCSS('background-image',/linear-gradient/);else await expect(mini).toHaveCSS('background-image','none');
  boxes.push(await mini.locator('button:visible,strong:visible,.cover:visible').evaluateAll(nodes=>nodes.map(node=>{const r=node.getBoundingClientRect();return [r.x,r.y,r.width,r.height].map(Math.round);})));
  await target.screenshot({path:`${shots}/${mode}-${density}-${on?'on':'off'}.png`});
  await mini.getByRole('button',{name:'Open Up next',exact:true}).click();await target.waitForTimeout(300);await target.screenshot({path:`${shots}/${mode}-${density}-queue-${on?'on':'off'}.png`});
 }
 expect(boxes[0]).toEqual(boxes[1]);
});
test('the Cover colors switch updates the preview and survives reload',async({page})=>{
 await page.goto('/?fixture=1');await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await page.locator('[data-track-id="1"]').hover();await page.locator('[data-track-id="1"] .row-play').click();
 await chooseSection(page,'Settings');const toggle=page.getByRole('switch',{name:'Cover colors',exact:true}),preview=page.locator('.mini-preview .mini-player');
 await expect(toggle).toBeChecked();await expect(preview).toHaveCSS('background-image',/linear-gradient/);
 await page.locator('.mini-presets').screenshot({path:`${shots}/settings.png`});
 await toggle.focus();await page.keyboard.press('Space');await expect(toggle).not.toBeChecked();await expect(preview).toHaveCSS('background-image','none');
 await page.reload();await chooseSection(page,'Settings');await expect(page.getByRole('switch',{name:'Cover colors',exact:true})).not.toBeChecked();
});
