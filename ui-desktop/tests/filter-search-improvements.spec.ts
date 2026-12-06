import {test,expect} from '@playwright/test';

test('LibraryFilter shows active chips, badge, footer count, new sort choices, and smart empty recovery',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Albums',exact:true}).click();
 const trigger=page.getByRole('button',{name:'Filter',exact:true});
 await trigger.click();
 const panel=page.locator('#library-filter-panel');
 await expect(panel).toBeVisible();
 await expect(panel.locator('.filter-footer-count')).toContainText('12 of 12 albums');
 await expect(panel.getByRole('button',{name:'Reset filters',exact:true})).toHaveAttribute('data-active','false');
 await expect(panel.getByRole('button',{name:'Reset filters',exact:true})).toBeDisabled();

 // Sort by Artist
 await panel.getByRole('button',{name:'Sort',exact:true}).click();
 await page.getByRole('menuitemradio',{name:'Artist',exact:true}).click();
 await expect(panel.getByRole('button',{name:'Reset filters',exact:true})).toHaveAttribute('data-active','true');
 await expect(panel.getByRole('button',{name:'Reset filters',exact:true})).toBeEnabled();

 // Filter by Favorites only + Quality
 await panel.getByRole('switch',{name:'Favorites only',exact:true}).click();
 await panel.getByRole('button',{name:'Quality',exact:true}).click();
 await page.getByRole('menuitemradio',{name:'Lossless',exact:true}).click();

 // Badge and removable chips appear
 await expect(trigger.locator('.filter-badge')).toHaveText('2');
 const chips=page.getByRole('group',{name:'Active filters'});
 await expect(chips.getByRole('button',{name:'Remove Favorites filter',exact:true})).toBeVisible();
 await expect(chips.getByRole('button',{name:'Remove Lossless filter',exact:true})).toBeVisible();
 await expect(chips.getByRole('button',{name:'Reset',exact:true})).toBeVisible();

 // Remove one chip directly
 await page.keyboard.press('Escape');
 await chips.getByRole('button',{name:'Remove Lossless filter',exact:true}).click();
 await expect(trigger.locator('.filter-badge')).toHaveText('1');

 // Combine with Find to hit smart empty state with both recovery buttons
 await page.keyboard.press('Control+f');
 await page.getByRole('searchbox',{name:'Find in Albums',exact:true}).fill('no-such-album-xyz');
 await expect(page.getByText('No albums match the current filters and search.')).toBeVisible();
 const empty=page.locator('#library-content');
 await expect(empty.getByRole('button',{name:'Reset filters',exact:true})).toBeVisible();
 await expect(empty.getByRole('button',{name:'Clear Find',exact:true})).toBeVisible();
 await empty.getByRole('button',{name:'Reset filters',exact:true}).click();
 await expect(page.getByText('Try a different search.')).toBeVisible();
 await page.getByRole('button',{name:'Clear Find',exact:true}).click();
 await expect(page.locator('.collection-card')).toHaveCount(12);
});

test('Artists supports local Find and interactive Tips insert filter snippets',async({page})=>{
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Artists',exact:true}).click();
 await page.getByRole('button',{name:'Find in this list',exact:true}).click();
 const field=page.getByRole('searchbox',{name:'Find in Artists',exact:true});
 await expect(field).toBeFocused();
 await field.fill('Moonspindle');
 await expect(page.locator('.collection-card')).toHaveCount(1);
 await expect(page.locator('.list-find-count')).toContainText('1 of');

 await field.fill('nonexistent-artist-xyz');
 await expect(page.getByText('No artists found.')).toBeVisible();
 await page.getByRole('button',{name:'Clear Find',exact:true}).click();
 await expect(page.locator('.list-find')).toHaveCount(0);

 // Interactive Tips in Songs
 await page.getByRole('button',{name:'Songs',exact:true}).click();
 await page.keyboard.press('Control+f');
 const songField=page.getByRole('searchbox',{name:'Find in Songs',exact:true});
 await page.getByRole('button',{name:'Tips',exact:true}).click();
 await page.locator('.find-help-row',{hasText:'is:lossless'}).click();
 await expect(songField).toHaveValue('is:lossless');
 await expect(songField).toBeFocused();
});

test('SuperCommand supports syntax filters, scope pills, match highlighting, genres, and clear button',async({page})=>{
 await page.goto('/?fixture=1');
 await page.keyboard.press('Meta+k');
 const input=page.getByRole('combobox',{name:'SuperCommand search'});
 await input.fill('Moonspindle');

 // Clear search button appears
 await expect(page.getByRole('button',{name:'Clear search',exact:true})).toBeVisible();

 // Scope tabs appear with counts
 const tabs=page.getByRole('tablist',{name:'Filter search results'});
 await expect(tabs).toBeVisible();
 await expect(tabs.getByRole('tab',{name:'All',exact:true})).toHaveAttribute('aria-selected','true');
 await expect(page.locator('.command-results mark').first()).toBeVisible();

 // Switch scope to Albums
 await tabs.getByRole('tab',{name:/^Albums/}).click();
 await expect(page.locator('.command-group')).toHaveCount(1);
 await expect(page.locator('.command-group h3')).toHaveText('Albums');

 // Syntax filter in SuperCommand
 await input.fill('is:favorite');
 await expect(page.locator('.command-results [role="option"]').first()).toBeVisible();

 // Clear search restores default state
 await page.getByRole('button',{name:'Clear search',exact:true}).click();
 await expect(input).toHaveValue('');
 await expect(tabs).toHaveCount(0);
});

test('a genre opened by SuperCommand can recover from saved album filters',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('musicos-fixture-preferences',JSON.stringify({library_filters:{quality:'lossy'}})));
 await page.goto('/?fixture=1');
 await page.keyboard.press('Meta+k');
 await page.getByRole('combobox',{name:'SuperCommand search'}).fill('Electronic');
 const genre=page.getByRole('group',{name:'Genres',exact:true}).getByRole('option').first();
 await genre.click();
 await expect(page.getByText('No albums match the current filters.')).toBeVisible();
 await page.getByRole('button',{name:'Reset filters',exact:true}).click();
 await expect(page.locator('.collection-card').first()).toBeVisible();
});

for(const mode of ['light','dark']){
 test(`visual QA screenshots in ${mode} mode`,async({page})=>{
  await page.addInitScript(m=>localStorage.setItem('musicos-fixture-preferences',JSON.stringify({interface_percent:100,appearance:{mode:m,source:'artwork',accent:'#ff00ff',saturation:150,tint:20}})),mode);
  await page.setViewportSize({width:1280,height:800});
  await page.goto('/?fixture=1');

  // 1. Albums with active filter chips + filter panel open
  await page.getByRole('button',{name:'Albums',exact:true}).click();
  await page.getByRole('button',{name:'Filter',exact:true}).click();
  const panel=page.locator('#library-filter-panel');
  await panel.getByRole('switch',{name:'Favorites only',exact:true}).click();
  await panel.getByRole('button',{name:'Quality',exact:true}).click();
  await page.getByRole('menuitemradio',{name:'Lossless',exact:true}).click();
  await page.screenshot({path:`out/filter-search-qa/albums-filter-${mode}.png`});
  await page.keyboard.press('Escape');

  // 2. SuperCommand with scope pills & highlights
  await page.keyboard.press('Meta+k');
  await page.getByRole('combobox',{name:'SuperCommand search'}).fill('Moonspindle');
  await page.locator('.supercommand').evaluate(async el=>{await Promise.all(el.getAnimations().map(a=>a.finished.catch(()=>{})));});
  await page.screenshot({path:`out/filter-search-qa/supercommand-${mode}.png`});
  await page.keyboard.press('Escape');

  // 3. Songs Find with interactive Tips open
  await page.getByRole('button',{name:'Songs',exact:true}).click();
  await page.keyboard.press('Control+f');
  await page.getByRole('button',{name:'Tips',exact:true}).click();
  await expect(page.locator('.find-help')).toBeVisible();
  await page.locator('.find-help').evaluate(async el=>{await Promise.all(el.getAnimations().map(a=>a.finished.catch(()=>{})));});
  await page.screenshot({path:`out/filter-search-qa/list-find-tips-${mode}.png`});
 });
}
