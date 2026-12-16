import {expect,test,type Page} from '@playwright/test';
import {contrast,customAppearance,themePalette} from '../src/appearance';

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
 await expect(page.getByRole('button',{name:'Edit theme'})).toBeFocused();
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

test('theme presets and exact colors remain usable in a compact settings window',async({page})=>{
 await page.setViewportSize({width:480,height:480});
 await page.emulateMedia({colorScheme:'dark',reducedMotion:'reduce'});
 await page.goto('/?fixture=1&scale=150&mode=system');
 await settings(page);
 const opener=page.getByRole('button',{name:'New theme'});
 await opener.press('Enter');
 const editor=page.getByRole('form',{name:'Create custom theme'});
 await editor.getByRole('textbox',{name:'Theme name'}).fill('High contrast');
 const hex=editor.getByRole('textbox',{name:'Accent hex code'});
 const save=editor.getByRole('button',{name:'Save theme'});
 const preview=editor.getByRole('group',{name:'Theme sample'});
 const rose=editor.getByRole('button',{name:'Rose'});
 await rose.press('Space');
 await expect(rose).toHaveAttribute('aria-pressed','true');
 await expect(hex).toHaveValue('#A63853');
 await expect(preview).toHaveCSS('--surface-color',darkSurface);

 await hex.fill('#ff');
 await hex.press('Tab');
 await expect(hex).toHaveAccessibleDescription('Enter six hex digits, like #0064DF.');
 await expect(save).toBeDisabled();
 await expect(preview).toHaveCSS('--surface-color',darkSurface);
 await hex.fill('00ff00');
 await hex.press('Tab');
 await expect(hex).toHaveValue('#00FF00');
 await expect(editor.getByLabel('Custom accent')).toHaveValue('#00ff00');
 const tint=editor.getByRole('slider',{name:'Theme surface tint'});
 await tint.press('End');
 await expect(tint).toHaveAttribute('aria-valuetext','40%');

 for(const mode of ['Light','Dark']){
  const segment=editor.getByRole('button',{name:mode,exact:true});
  await segment.click();
  await expect(segment).toHaveCSS('background-color','rgba(0, 0, 0, 0)');
  const colors=await preview.evaluate(el=>{
   const card=el.querySelector('.theme-preview-card')!;
   const detail=el.querySelector('.theme-preview-detail')!;
   const play=el.querySelector('.theme-preview-play')!;
   const playGlyph=play.querySelector('polygon')!;
   const rgbToHex=(value:string)=>'#'+value.match(/\d+/g)!.slice(0,3).map(part=>Number(part).toString(16).padStart(2,'0')).join('');
   return [[el,el],[card,card],[detail,card]].map(([foreground,background])=>[
    rgbToHex(getComputedStyle(foreground).color),rgbToHex(getComputedStyle(background).backgroundColor),
   ] as const).concat([[rgbToHex(getComputedStyle(playGlyph).stroke),rgbToHex(getComputedStyle(play).backgroundColor)]]);
  });
  for(const [ink,surface] of colors)expect(contrast(ink,surface)).toBeGreaterThanOrEqual(4.5);
 }
 expect(await editor.evaluate(el=>el.scrollWidth-el.clientWidth)).toBeLessThanOrEqual(1);
 await save.click();
 await expect(page.getByRole('button',{name:'Theme colors'})).toContainText('High contrast');
 await expect(opener).toBeFocused();
});
