import {test,expect} from '@playwright/test';

test('iCloud folder syncs one shared library on iPhone without a merge step',async({page})=>{
 await page.setViewportSize({width:390,height:700});
 await page.goto('/?fixture=cloud');
 await page.getByRole('button',{name:'Settings',exact:true}).click();
 const settings=page.getByRole('dialog',{name:'Settings',exact:true});
 await settings.getByText('iCloud Drive',{exact:true}).click();
 await settings.getByRole('button',{name:'Choose iCloud Drive folder'}).click();
 await expect(settings.getByText('Music copies',{exact:true})).toBeVisible();
 await settings.getByRole('switch',{name:/Save in background/}).check();
 await expect(settings.getByRole('switch',{name:/Save in background/})).toBeChecked();
 const devices=settings.getByRole('list',{name:'Devices in this library'});
 await expect(devices).toContainText('Studio iPhone');
 await expect(settings.getByRole('button',{name:'Review',exact:true})).toHaveCount(0);
 await expect(settings.getByText(/Songs stream from iCloud Drive/)).toBeVisible();
 await expect(settings.getByText(/6 streaming from iCloud/)).toBeVisible();
 await expect(settings.getByRole('switch',{name:/Stream from iCloud/})).toBeChecked();
 await settings.getByRole('button',{name:'Sync now'}).click();
 await expect(settings.getByText(/Last synced/)).toBeVisible();
 await settings.getByRole('button',{name:'Clear streaming cache'}).click();
 await expect(settings.getByRole('button',{name:'Clear streaming cache'})).toBeDisabled();
 await settings.getByRole('switch',{name:/Stream from iCloud/}).uncheck();
 await expect(settings.getByText('In sync. Songs are available offline.')).toBeVisible();
 await expect(settings.getByText(/streaming from iCloud/)).toHaveCount(0);
 await settings.getByRole('button',{name:'Disconnect folder'}).click();
 await expect(settings.getByRole('button',{name:'Choose iCloud Drive folder'})).toBeVisible();
 expect(await settings.evaluate(el=>el.scrollWidth-el.clientWidth)).toBeLessThan(2);
});
