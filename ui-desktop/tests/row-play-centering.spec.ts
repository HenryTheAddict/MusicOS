import {test,expect,type Page} from '@playwright/test';
async function iconInsideTitle(page:Page){
 const row=page.locator('.track-row').nth(3);await row.hover();
 const control=row.locator('.track-title>.row-play');await expect(control).toHaveCSS('opacity','1');
 const [icon,cell,label]=await Promise.all([control.locator('svg').boundingBox(),row.locator('.track-title').boundingBox(),row.locator('.track-label').boundingBox()]);
 expect(icon!.y).toBeGreaterThanOrEqual(cell!.y);
 expect(icon!.y+icon!.height).toBeLessThanOrEqual(cell!.y+cell!.height);
 expect(Math.abs((icon!.y+icon!.height/2)-(label!.y+label!.height/2))).toBeLessThan(1.5);
}
test('album row Play stays whole and centered beside a one-line title',async({page})=>{
 await page.goto('/?fixture=1');await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await iconInsideTitle(page);
 // Centering must not rely on the individual translate property.
 await page.addStyleTag({content:'.track-title>.row-play{translate:none!important}'});
 await iconInsideTitle(page);
});
test('Songs row Play stays whole and centered beside title and credits',async({page})=>{
 await page.goto('/?fixture=1');await page.getByRole('button',{name:'Songs',exact:true}).click();
 await iconInsideTitle(page);
});
