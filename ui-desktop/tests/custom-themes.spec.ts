import {expect,test,type Page} from '@playwright/test';
import {customAppearance,themePalette} from '../src/appearance';

async function settings(page:Page){
 await page.getByRole('button',{name:'Choose section',exact:true}).click();
 await page.getByRole('menuitem',{name:'Settings',exact:true}).click();
}
async function choose(page:Page,label:string,name:string){
 await page.getByRole('button',{name:label,exact:true}).click();
 await page.getByRole('menuitemradio',{name,exact:false}).click();
}
const colors={accent:'#a63853',saturation:100,tint:15};
const light=themePalette(customAppearance('light',colors),null,false)!;
const dark=themePalette(customAppearance('dark',colors),null,false)!;
const cssColor=(hex:string)=>`rgb(${[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16)).join(', ')})`;
const lightSurface=cssColor(light.background),darkSurface=cssColor(dark.background);

test('custom themes can be previewed, saved, selected, renamed, duplicated, and removed',async({page})=>{
 await page.emulateMedia({colorScheme:'light',reducedMotion:'reduce'});
 await page.goto('/?fixture=1');
 await settings(page);
 await choose(page,'Theme colors','From artwork');
 await page.getByRole('button',{name:'New theme'}).click();
 const editor=page.getByRole('form',{name:'Create custom theme'});
 const name=editor.getByRole('textbox',{name:'Theme name'});
 await expect(name).toBeFocused();
 await expect(editor.getByRole('button',{name:'Save theme'})).toBeDisabled();
 await name.fill('Orchard');
 await editor.getByLabel('Custom accent').fill(colors.accent);
 const preview=editor.locator('.theme-preview');
 await expect(preview).toHaveCSS('--surface-color',lightSurface);
 await editor.getByRole('button',{name:'Dark'}).click();
 await expect(preview).toHaveCSS('--surface-color',darkSurface);
 expect(await editor.getByRole('group',{name:'Preview appearance'}).evaluate(node=>getComputedStyle(node,'::before').transitionDuration)).toBe('0s');
 await editor.getByRole('button',{name:'Save theme'}).click();
 const selection=page.getByRole('button',{name:'Theme colors'});
 await expect(selection).toContainText('Orchard');
 await expect(page.locator('html')).toHaveCSS('--surface-color',lightSurface);

 await choose(page,'Appearance mode','Dark');
 await expect(page.locator('html')).toHaveCSS('--surface-color',darkSurface);
 await page.reload();
 await expect(page.locator('html')).toHaveCSS('--surface-color',darkSurface);
 await expect(page.locator('html')).toHaveCSS('transition-duration','0s');
 await settings(page);
 await expect(selection).toContainText('Orchard');
 await choose(page,'Appearance mode','System');
 await expect(page.locator('html')).toHaveCSS('--surface-color',lightSurface);
 await page.emulateMedia({colorScheme:'dark',reducedMotion:'reduce'});
 await expect(page.locator('html')).toHaveCSS('--surface-color',darkSurface);

 await page.getByRole('button',{name:'Edit theme'}).click();
 const edit=page.getByRole('form',{name:'Edit custom theme'});
 await edit.getByRole('textbox',{name:'Theme name'}).fill('Unsaved change');
 await page.keyboard.press('Escape');
 await expect(edit).toHaveCount(0);
 await expect(selection).toContainText('Orchard');
 await page.getByRole('button',{name:'Edit theme'}).click();
 await edit.getByRole('textbox',{name:'Theme name'}).fill('Rose Orchard');
 await edit.getByRole('button',{name:'Save theme'}).click();
 await expect(selection).toContainText('Rose Orchard');
 await page.getByRole('button',{name:'Duplicate'}).click();
 await expect(name).toHaveValue('Rose Orchard copy');
 await editor.getByLabel('Custom accent').fill('#1c7268');
 await editor.getByLabel('Theme saturation').fill('120');
 await editor.getByLabel('Theme surface tint').fill('25');
 await editor.getByRole('button',{name:'Save theme'}).click();
 await expect(selection).toContainText('Rose Orchard copy');
 await expect(page.locator('html')).not.toHaveCSS('--surface-color',darkSurface);

 await choose(page,'Theme colors','Original blue');
 await expect(selection).toContainText('Original blue');
 await choose(page,'Theme colors','From artwork');
 await choose(page,'Theme colors','Rose Orchard copy');
 await page.getByRole('button',{name:'Delete theme',exact:true}).click();
 const confirm=page.getByRole('group',{name:'Confirm theme deletion'});
 await confirm.getByRole('button',{name:'Cancel',exact:true}).click();
 await expect(selection).toContainText('Rose Orchard copy');
 await page.getByRole('button',{name:'Delete theme',exact:true}).click();
 await confirm.getByRole('button',{name:'Delete permanently'}).click();
 await expect(selection).toContainText('From artwork');
 await selection.click();
 await expect(page.getByRole('menuitemradio',{name:'Rose Orchard copy'})).toHaveCount(0);
 await page.getByRole('menuitemradio',{name:'Rose Orchard'}).click();
 await expect(page.locator('html')).toHaveCSS('--surface-color',darkSurface);
 await page.getByRole('button',{name:'Reset theme'}).click();
 await expect(selection).toContainText('Original blue');
 await choose(page,'Theme colors','Rose Orchard');
 await expect(selection).toContainText('Rose Orchard');
});
