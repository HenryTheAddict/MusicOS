import {expect,test} from '@playwright/test';

test('HTDemucs can be downloaded and removed in the Models tab',async({page},testInfo)=>{
 await page.setViewportSize({width:1280,height:950});
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Choose section',exact:true}).click();
 await page.getByRole('menuitem',{name:'Settings',exact:true}).click();
 await page.getByRole('tab',{name:'Models',exact:true}).click();
 const card=page.getByRole('article',{name:'HTDemucs stem separation'});
 await expect(card.getByRole('status')).toHaveText('Not installed');
 await card.getByRole('button',{name:'Download stem model'}).click();
 await expect(card.getByRole('status')).toHaveText('Installed');
 const remove=card.getByRole('button',{name:'Remove stem model'});
 await remove.scrollIntoViewIfNeeded();
 await page.screenshot({path:testInfo.outputPath('models-htdemucs-installed.png'),animations:'disabled'});
 await remove.click();
 await expect(card.getByRole('status')).toHaveText('Not installed');
});
