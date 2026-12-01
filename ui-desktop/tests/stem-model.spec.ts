import {expect,test} from '@playwright/test';

test('the default Mel-Band RoFormer can be downloaded and removed in Models',async({page},testInfo)=>{
 await page.setViewportSize({width:1280,height:950});
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Choose section',exact:true}).click();
 await page.getByRole('menuitem',{name:'Settings',exact:true}).click();
 await page.getByRole('tab',{name:'Models',exact:true}).click();
 const card=page.getByRole('article',{name:'AI stem separation'});
 await expect(card.getByRole('button',{name:'Mel-Band RoFormer',exact:true})).toHaveAttribute('aria-pressed','true');
 await expect(card.getByRole('status')).toHaveText('Not installed');
 await card.getByRole('button',{name:'Download stem model'}).click();
 await expect(card.getByRole('status')).toHaveText('Installed');
 const remove=card.getByRole('button',{name:'Remove stem model'});
 await remove.scrollIntoViewIfNeeded();
 await page.screenshot({path:testInfo.outputPath('models-roformer-installed.png'),animations:'disabled'});
 await remove.click();
 await expect(card.getByRole('status')).toHaveText('Not installed');
});

test('stem variants are installed independently and the active model is selectable',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Choose section',exact:true}).click();
 await page.getByRole('menuitem',{name:'Settings',exact:true}).click();
 await page.getByRole('tab',{name:'Models',exact:true}).click();
 const card=page.getByRole('article',{name:'AI stem separation'});
 const variants=card.getByRole('group',{name:'Stem model variant'});
 const install=async()=>{
  await card.getByRole('button',{name:'Download stem model'}).click();
  await expect(card.getByRole('status')).toHaveText('Installed');
 };
 await install();
 await variants.getByRole('button',{name:'HTDemucs · 6 stems'}).click();
 await expect(card.getByRole('status')).toHaveText('Not installed');
 await install();
 await card.getByRole('button',{name:'Use HTDemucs · 6 stems for stems'}).click();
 await expect(card.getByText(/Selected for stem separation/)).toBeVisible();
 await expect.poll(()=>page.evaluate(()=>JSON.parse(localStorage.getItem('musicos-fixture-preferences')??'{}').stem_model)).toBe('htdemucs6s');
 await variants.getByRole('button',{name:'HTDemucs · 4 stems'}).click();
 await expect(card.getByRole('status')).toHaveText('Not installed');
 await variants.getByRole('button',{name:'Mel-Band RoFormer',exact:true}).click();
 await expect(card.getByRole('status')).toHaveText('Installed');
 await expect(card.getByText(/Selected for stem separation/)).toHaveCount(0);
});
