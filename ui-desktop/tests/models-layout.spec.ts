import {expect,test,type Locator} from '@playwright/test';

test.use({reducedMotion:'reduce'});

function geometry(buttons:Locator){
 return buttons.evaluateAll(controls=>{
  const rect=({x,y,width,height}:DOMRect)=>({x,y,width,height});
  return controls.map(control=>{
   const range=document.createRange();
   range.selectNodeContents(control.querySelector('span')!);
   return {control:rect(control.getBoundingClientRect()),label:rect(range.getBoundingClientRect())};
  });
 });
}

for(const mode of ['light','dark'] as const){
 for(const width of [690,1280]){
  test(`Models uses themed cube ink and keeps labels aligned in ${mode} at ${width}px`,async({page})=>{
   await page.setViewportSize({width,height:950});
   await page.addInitScript(mode=>localStorage.setItem('musicos-fixture-preferences',JSON.stringify({
    appearance:{mode,source:'blue',accent:'#0064df',saturation:100,tint:15},
   })),mode);
   await page.goto('/?fixture=1');
   await page.getByRole('button',{name:'Choose section',exact:true}).click();
   await page.getByRole('menuitem',{name:'Settings',exact:true}).click();
   await expect(page.locator('.app-shell')).toHaveAttribute('data-theme-mode',mode);
   const models=page.getByRole('tab',{name:'Models',exact:true});
   const icon=models.locator('[data-icon=Models] svg');
   await expect(icon).toBeVisible();
   await expect(icon).toHaveAttribute('viewBox','0 0 32 32');
   const outline=icon.locator('path').first();
   await expect(outline).toHaveCSS('fill','none');
   await expect(outline).toHaveCSS('stroke-width','2px');
   await expect(icon.locator('line')).toHaveAttribute('x1','16');
   const stroke=()=>outline.evaluate(path=>getComputedStyle(path).stroke);
   const unselectedInk=await stroke();
   expect(unselectedInk).not.toBe('none');
   await page.evaluate(()=>document.fonts.ready.then(()=>undefined));
   const tabs=page.getByRole('tablist',{name:'Settings categories'}).getByRole('tab');
   const tabGeometry=await geometry(tabs);
   await models.click();
   await expect(models).toHaveAttribute('aria-selected','true');
   expect(await stroke()).not.toBe('none');
   await expect.poll(stroke).not.toBe(unselectedInk);
   expect(await geometry(tabs)).toEqual(tabGeometry);

   for(const name of ['Depth model variant','Stem model variant']){
    const group=page.getByRole('group',{name,exact:true});
    await group.scrollIntoViewIfNeeded();
    const buttons=group.getByRole('button');
    const initial=await geometry(buttons);
    const variants=await buttons.all();
    for(const variant of [...variants.slice(1),variants[0]]){
     await variant.click();
     await expect(variant).toHaveAttribute('aria-pressed','true');
     expect(await geometry(buttons),`${name}: control and text bounds`).toEqual(initial);
    }
   }
  });
 }
}
