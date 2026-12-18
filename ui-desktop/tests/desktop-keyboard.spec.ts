import {expect,test,type Page} from '@playwright/test';
import {chooseSection,settleAnimations} from './support/ui';

async function playAlbum(page:Page){
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Open Bubblewrap Lagoon',exact:true}).click();
 await page.getByRole('button',{name:'Play collection',exact:true}).click();
 await settleAnimations(page);
}

function playbackActions(page:Page){
 return page.evaluate(()=>(window as unknown as {__musicosCalls:{command:string;args:{action:{type:string}}}[]})
  .__musicosCalls.filter(call=>call.command==='playback').map(call=>call.args.action.type));
}

test('Space toggles once from a range, Quick Audio slider, or Mini Player button and does not consume search text',async({page})=>{
 await playAlbum(page);
 await page.getByRole('slider',{name:'Playback position',exact:true}).focus();
 await page.keyboard.down('Space');
 await page.keyboard.down('Space');
 await page.keyboard.up('Space');
 const bar=page.getByRole('region',{name:'Now playing'});
 await expect(bar.getByRole('button',{name:'Play',exact:true})).toBeVisible();
 await expect.poll(()=>playbackActions(page)).toEqual(['play','toggle']);

 await bar.getByRole('button',{name:/Audio quality/}).click();
 const audio=page.getByRole('dialog',{name:'Audio controls',exact:true});
 await audio.getByRole('slider',{name:'Bass gain',exact:true}).press('Space');
 await expect(bar.getByRole('button',{name:'Pause',exact:true})).toBeVisible();
 await audio.getByRole('button',{name:'Close audio controls',exact:true}).press('Space');
 await expect(audio).not.toBeVisible();

 await page.keyboard.press('ControlOrMeta+k');
 const search=page.getByRole('combobox',{name:'SuperCommand search'});
 await expect(search).toBeFocused();
 await search.fill('Bubblewrap');
 await page.keyboard.press('Space');
 await expect(search).toHaveValue('Bubblewrap ');
 expect(await playbackActions(page)).toEqual(['play','toggle','toggle']);
 await page.keyboard.press('Escape');
 await expect(search).toHaveCount(0);

 await page.getByRole('button',{name:'musicOS actions',exact:true}).click();
 await page.getByRole('menuitem',{name:'Mini Player',exact:true}).click();
 const mini=page.getByRole('region',{name:'Mini Player',exact:true});
 await expect(mini).toBeVisible();
 const next=mini.getByRole('button',{name:'Next track',exact:true});
 await page.keyboard.press('Tab');
 await next.focus();
 await page.keyboard.press('Space');
 await expect(mini.getByRole('button',{name:'Play',exact:true})).toBeVisible();
 expect(await playbackActions(page)).toEqual(['play','toggle','toggle','toggle']);
});

test('Tab stays in the app, wraps in the search dialog and restores focus on Escape',async({page})=>{
 await page.goto('/?fixture=1');
 await settleAnimations(page);
 const skip=page.locator('.skip-link');
 await page.keyboard.press('Tab');
 await expect(skip).toBeFocused();
 await page.keyboard.press('Shift+Tab');
 expect(await page.evaluate(()=>document.hasFocus()&&document.activeElement!==document.body)).toBe(true);
 await page.keyboard.press('Tab');
 await expect(skip).toBeFocused();
 await page.keyboard.press('Enter');
 const content=page.locator('#library-content');
 await expect(content).toBeFocused();
 await expect(content.getByRole('region',{name:'Your collections'}).getByRole('button',{name:/Favorites/})).toBeVisible();
 await page.keyboard.press('Tab');
 expect(await content.evaluate(el=>el.contains(document.activeElement)&&el!==document.activeElement)).toBe(true);

 const opener=page.getByRole('button',{name:'Search music and commands',exact:true});
 await opener.click();
 const dialog=page.getByRole('dialog',{name:'SuperCommand',exact:true});
 const field=dialog.getByRole('combobox');
 await expect(field).toBeFocused();
 await field.fill('zzzz-no-songs-found');
 const close=dialog.getByRole('button',{name:'Close SuperCommand',exact:true});
 await expect(dialog.getByText('No matches.',{exact:false})).toBeVisible();
 await page.keyboard.press('Shift+Tab');
 await expect(close).toBeFocused();
 await page.keyboard.press('Tab');
 await expect(field).toBeFocused();
 await page.keyboard.press('Escape');
 await expect(dialog).toHaveCount(0);
 await expect(opener).toBeFocused();
});

test('Tab enters Quick Audio and wraps to the close button instead of leaving the popover',async({page})=>{
 await page.goto('/?fixture=1');
 await settleAnimations(page);
 const quality=page.locator('.now-playing').getByRole('button',{name:/Audio quality/});
 await quality.click();
 const audio=page.getByRole('dialog',{name:'Audio controls',exact:true});
 const close=audio.getByRole('button',{name:'Close audio controls',exact:true});
 const details=audio.getByText('Playback details',{exact:true});
 await expect(audio).toBeVisible();
 await page.keyboard.press('Tab');
 await expect(close).toBeFocused();
 await page.keyboard.press('Shift+Tab');
 await expect(details).toBeFocused();
 await page.keyboard.press('Tab');
 await expect(close).toBeFocused();
 await page.keyboard.press('Escape');
 await expect(audio).not.toBeVisible();
 await expect(quality).toBeFocused();
});

test('Space still activates modal buttons and native disclosures with a track loaded',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('musicos-fixture-collections',JSON.stringify([
  {id:'playlist/1',name:'Listening mix',track_ids:[1,2,3],kind:'manual',artwork_choice:'collage'},
 ])));
 await playAlbum(page);
 await page.getByRole('button',{name:'Back to Home',exact:true}).click();
 await settleAnimations(page);
 await page.locator('.home-collection-grid .home-collection-open').first().click({button:'right'});
 await page.getByRole('menuitem',{name:'Delete collection…',exact:true}).click();
 const dialog=page.getByRole('dialog',{name:'Delete Listening mix?',exact:true});
 await expect(dialog.getByRole('button',{name:'Cancel',exact:true})).toBeFocused();
 await page.keyboard.press('Space');
 await expect(dialog).toHaveCount(0);
 await expect(page.getByRole('button',{name:'Open playlist Listening mix',exact:true})).toBeVisible();

 await chooseSection(page,'Settings');
 await page.getByRole('tab',{name:'General',exact:true}).click();
 const disclosure=page.locator('summary').filter({hasText:'Controller buttons'});
 await disclosure.press('Space');
 await expect(disclosure.locator('..')).toHaveAttribute('open','');
 await page.getByRole('button',{name:'Open welcome setup',exact:true}).click();
 const setup=page.locator('dialog.onboarding');
 await setup.getByRole('button',{name:'Close setup',exact:true}).press('Space');
 await expect(setup).toHaveCount(0);
 expect(await playbackActions(page)).toEqual(['play']);
});

test('Space activates Cancel by default when forgetting a folder',async({page})=>{
 await playAlbum(page);
 await chooseSection(page,'Settings');
 await page.getByRole('tab',{name:'Library',exact:true}).click();
 await page.getByRole('button',{name:'Remove from library',exact:true}).click();
 await page.getByRole('button',{name:'Forget…',exact:true}).click();
 const dialog=page.getByRole('dialog',{name:'Forget folder',exact:true});
 await expect(dialog.getByRole('button',{name:'Cancel',exact:true})).toBeFocused();
 await page.keyboard.press('Space');
 await expect(dialog).toHaveCount(0);
 await expect(page.getByRole('button',{name:'Restore folder',exact:true})).toBeVisible();
 expect(await playbackActions(page)).toEqual(['play']);
});
