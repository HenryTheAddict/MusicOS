import{test,expect}from'@playwright/test';
test.use({browserName:'webkit'});
test('full lyrics progressively blur upcoming cues and clear them during manual scrolling',async({page})=>{
 await page.goto('/?fixture=1&lyrics=1&lyricsCase=words');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const pane=page.locator('.lyrics-pane[data-variant=full]');
 const lines=pane.locator('.lyric-line');
 const current=pane.locator('.lyric-line[data-current=true]').first();
 await expect(lines).toHaveCount(4);
 await page.mouse.move(10,10);
 await expect(current).toHaveCSS('opacity','1');
 await expect(current).toHaveCSS('filter','none');
 await expect(lines.first()).toHaveCSS('filter','none');
 const upcoming=pane.locator('.lyric-line:not([data-current=true],[data-past=true])');
 expect(await upcoming.first().locator('.lyric-word').first().evaluate(el=>[getComputedStyle(el,'::before').opacity,getComputedStyle(el,'::after').opacity])).toEqual(['1','0']);
 expect(await current.evaluate(el=>getComputedStyle(el,'::before').content)).toBe('none');
 await expect(upcoming).toHaveCount(2);
 await expect(upcoming.first()).toHaveCSS('filter','blur(0.55px)');
 await expect(upcoming.last()).toHaveCSS('filter','blur(1.1px)');
 await expect(upcoming.last()).toBeInViewport({ratio:.9});
 const surrounding=pane.locator('.lyric-line:not([data-current=true])');
 expect(await surrounding.evaluateAll(rows=>rows.every(row=>Number(getComputedStyle(row).opacity)<1))).toBe(true);
 const scroll=pane.locator('.lyrics-lines');
 const offset=()=>scroll.evaluate(el=>el.scrollTop);
 const followingOffset=await offset();
 await scroll.hover();
 await page.mouse.wheel(0,100);
 await page.mouse.move(10,10);
 await expect(pane).toHaveAttribute('data-following','false');
 await expect.poll(offset).toBeGreaterThan(followingOffset+10);
 for(const cue of await surrounding.all()){
  await expect(cue).toHaveCSS('opacity','1');
  await expect(cue).toHaveCSS('filter','none');
 }
 await pane.getByRole('button',{name:'Follow lyrics',exact:true}).click();
 await expect(pane).toHaveAttribute('data-following','true');
 await expect.poll(async()=>Math.abs(await offset()-followingOffset)).toBeLessThan(2);
 await expect(upcoming.last()).toHaveCSS('filter','blur(1.1px)');
});
test('native titlebar selector stays beside lights at narrow widths and all scales',async({page})=>{
 for(const scale of[80,100,125,150]){await page.setViewportSize({width:1280,height:800});await page.goto('/?fixture=1&lyrics=1');await page.evaluate(s=>localStorage.setItem('musicos-fixture-preferences',JSON.stringify({interface_percent:s})),scale);await page.reload();await page.getByRole('button',{name:'Open lyrics',exact:true}).click();await page.setViewportSize({width:480,height:480});await page.locator('.expanded-player').evaluate(el=>{el.setAttribute('data-native-titlebar','true');(el as HTMLElement).style.setProperty('--player-titlebar-top','12px');});await page.mouse.move(200,20);await page.keyboard.press('Tab');await page.locator('.lyrics-fullscreen').focus();const header=page.locator('.expanded-player-header'),tabs=header.locator('[data-player-cycle]');const b=await header.boundingBox(),t=await tabs.boundingBox(),actions=await header.locator('.expanded-header-actions').boundingBox();expect(b!.x).toBeGreaterThanOrEqual(88);expect(Math.abs(t!.y+t!.height/2-b!.y-b!.height/2)).toBeLessThan(1);expect(t!.x+t!.width).toBeLessThanOrEqual(actions!.x+1);expect(actions!.x+actions!.width).toBeLessThanOrEqual(480);await page.screenshot({path:`out/lyric-blur-titlebar-2026-10-31/titlebar-${scale}.png`});}
});

test('idle narrow lyrics retain their own space beneath song identification',async({page})=>{await page.goto('/?fixture=1&lyrics=1');await page.getByRole('button',{name:'Open lyrics',exact:true}).click();await page.setViewportSize({width:480,height:480});await page.mouse.move(10,10);await expect(page.locator('.expanded-player')).toHaveAttribute('data-chrome','hidden',{timeout:4000});const song=await page.locator('.expanded-playing-view').boundingBox(),lyrics=await page.locator('.expanded-lyrics-view').boundingBox();expect(lyrics!.y).toBeGreaterThanOrEqual(song!.y+song!.height);});
