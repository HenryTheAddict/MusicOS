import {test,expect} from '@playwright/test';
import {openSparklistCreator} from './support/ui';
async function playlist(page:import('@playwright/test').Page,enabled=false){
 await page.addInitScript(enabled=>{localStorage.setItem('musicos-fixture-preferences',JSON.stringify({sparklist_beta:enabled,appearance:{mode:'dark',source:'artwork',accent:'#0064df',saturation:100,tint:15}}));localStorage.setItem('musicos-fixture-collections',JSON.stringify([{id:'playlist/1',name:'Morning',track_ids:[1],kind:'manual',spark:null,artwork_choice:'collage'}]));},enabled);
 await page.goto('/?fixture=1&sparkSetup=1');await page.getByRole('button',{name:'Open playlist Morning',exact:true}).click();
}
test('Manage models closes the Sparklist creator and opens Models on the first Settings visit',async({page})=>{
 await page.goto('/?fixture=1');
 await openSparklistCreator(page);
 const dialog=page.getByRole('dialog',{name:'Create Sparklist',exact:true});
 await expect(page.locator('.settings')).toHaveCount(0);
 await dialog.getByRole('button',{name:'Manage models',exact:true}).focus();
 await page.keyboard.press('Enter');
 await expect(dialog).toHaveCount(0);
 await expect(page.getByRole('tab',{name:'Models',exact:true})).toHaveAttribute('aria-selected','true');
 await expect(page.getByRole('heading',{name:'CLAP for Sparklist',exact:true})).toBeVisible();
 await expect(page.getByRole('tab',{name:'Models',exact:true})).toBeFocused();
 const model=page.getByRole('article',{name:'CLAP for Sparklist',exact:true});
 await model.getByText('Model, storage & details',{exact:true}).click();
 await expect(model.getByText(/Apache 2.0/)).toBeVisible();
});
test('Sparklist setup preserves the first step once and closing discards the draft',async({page})=>{
 await page.goto('/?fixture=1');
 await openSparklistCreator(page);
 const dialog=page.getByRole('dialog',{name:'Create Sparklist',exact:true});
 const picker=page.getByRole('dialog',{name:'Select starting song',exact:true});
 for(const id of [1,2]){
  await dialog.getByRole('button',{name:id===1?'Select song':'Add starting song',exact:true}).click();
  await picker.locator(`button[data-track-id="${id}"]`).click();
 }
 const seeds=dialog.getByRole('button',{name:/^Remove starting song /});
 const moods=['Bright','Dreamy'].map(name=>dialog.getByRole('button',{name,exact:true}));
 for(const mood of moods)await mood.click();
 const sliders=[['Sparklist length','40','25'],['Variety','70','50'],['Familiar to Discovery','35','50']] as const;
 for(const [name,value] of sliders)await dialog.getByRole('slider',{name}).fill(value);
 await dialog.getByRole('button',{name:'Manage models',exact:true}).click();
 await expect(dialog).toHaveCount(0);
 await expect(page.getByRole('tab',{name:'Models',exact:true})).toHaveAttribute('aria-selected','true');
 await page.getByRole('button',{name:'Choose section',exact:true}).click();
 await page.getByRole('menuitem',{name:'Library',exact:true}).click();
 await openSparklistCreator(page);
 await expect(seeds).toHaveCount(2);
 for(const mood of moods)await expect(mood).toHaveAttribute('aria-pressed','true');
 for(const [name,value] of sliders)await expect(dialog.getByRole('slider',{name})).toHaveValue(value);
 await dialog.getByRole('button',{name:'Close Sparklist creator',exact:true}).click();
 await expect(dialog).toHaveCount(0);
 await openSparklistCreator(page);
 await expect(seeds).toHaveCount(0);
 for(const mood of moods)await expect(mood).toHaveAttribute('aria-pressed','false');
 for(const [name,,value] of sliders)await expect(dialog.getByRole('slider',{name})).toHaveValue(value);
});
test('personal headings are Henry and setup opens Sparklists, not Audio Quality',async({page})=>{
 await playlist(page);const box=page.getByRole('region',{name:'Your playlists',exact:true});await expect(box.getByRole('heading',{name:'Henry',exact:true})).toBeVisible();await expect(page.locator('.sidebar-home')).toHaveText('Henry');
 const button=page.getByRole('button',{name:'Set up audio suggestions',exact:true});await expect(button).toBeVisible();
 const geometry=await button.evaluate(el=>{const b=el.getBoundingClientRect(),i=el.querySelector('.icon')!.getBoundingClientRect();return {center:Math.abs(i.y+i.height/2-b.y-b.height/2),icon:i.height,height:b.height};});expect(geometry.center).toBeLessThan(1);expect(geometry.icon).toBeLessThan(25);expect(geometry.height).toBeGreaterThanOrEqual(32);
 await page.screenshot({path:'out/rebuild-qa/spark-auto-suggestion-button.png'});await button.click();await expect(page.getByRole('heading',{name:'Sparklist beta',exact:true})).toBeVisible();await expect(page.getByRole('heading',{name:'Lossless & lossy audio',exact:true})).not.toBeVisible();
 await page.getByRole('switch',{name:'Experimental audio Sparklist beta'}).check();await expect(page.getByText('Model installed',{exact:true})).toBeVisible({timeout:7000});
 const installs=()=>page.evaluate(()=>(window as any).__musicosCalls.filter((call:any)=>call.command==='sparklist'&&call.args.request.action==='install_staged').length);expect(await installs()).toBe(1);
 await page.getByRole('button',{name:'Choose section',exact:true}).click();await page.getByRole('menuitem',{name:'Library',exact:true}).click();await expect(page.getByRole('button',{name:'Prepare audio suggestions',exact:true})).toBeVisible();expect(await installs()).toBe(1);
 await page.locator('.sidebar-home').click();await expect(page.getByRole('heading',{name:'Henry',exact:true}).first()).toBeVisible();
});
test('an already enabled playlist fetches its bundled model automatically without a folder picker',async({page})=>{
 await playlist(page,true);await expect(page.getByRole('button',{name:'Prepare audio suggestions',exact:true})).toBeVisible({timeout:7000});
 expect(await page.evaluate(()=>(window as any).__musicosCalls.filter((call:any)=>call.command==='sparklist'&&call.args.request.action==='install_staged').length)).toBe(1);
 const collections=await page.evaluate(()=>JSON.parse(localStorage.getItem('musicos-fixture-collections')!));expect(collections[0].track_ids).toEqual([1]);
});
