import{test,expect}from'@playwright/test';
import {settleAnimations} from './support/ui';
test.use({browserName:'webkit'});
test('lyrics and queue share a stable song column and progress reveals remaining time horizontally',async({page})=>{
 await page.goto('/?fixture=1&lyrics=1');await page.getByRole('button',{name:'Open lyrics',exact:true}).click();await page.mouse.move(600,300);
 const player=page.locator('.expanded-player'),song=player.locator('.expanded-playing-view'),rail=player.locator('.playback-rail-slot');
 const cycle=player.locator('[data-player-cycle]');
 await expect(player).toHaveAttribute('data-chrome','visible');
 await expect(cycle).toHaveAttribute('data-player-cycle','lyrics');
 await settleAnimations(page);
 const before=await song.boundingBox();
 await cycle.click();
 await expect(cycle).toHaveAttribute('data-player-cycle','playing');
 await cycle.click();
 await expect(cycle).toHaveAttribute('data-player-cycle','queue');
 await settleAnimations(page);const after=await song.boundingBox();expect(Math.abs(after!.x-before!.x)).toBeLessThan(1);expect(Math.abs(after!.y-before!.y)).toBeLessThan(1);const queue=await player.locator('.expanded-queue-view').boundingBox();expect(queue!.x).toBeGreaterThan(after!.x+after!.width);const width=(await rail.boundingBox())!.width;await rail.hover();await expect(player.locator('.remaining-time')).toBeVisible();await settleAnimations(page);const remaining=await player.locator('.playback-time').boundingBox(),bar=await rail.boundingBox();expect(bar!.width).toBeLessThan(width-20);expect(Math.abs(remaining!.x-bar!.x-bar!.width-8)).toBeLessThan(2);await expect(player.locator('.playback-time')).toHaveText(/^−\d+:\d{2}$/);expect(await page.evaluate(()=>(window as any).__musicosCalls.filter((c:any)=>c.command==='playback'))).toHaveLength(0);
});
test('the player cycle accepts a pointer click across the icon morph handoff',async({page})=>{
 await page.goto('/?fixture=1&lyrics=1');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 await page.mouse.move(600,300);
 const player=page.locator('.expanded-player'),cycle=player.locator('[data-player-cycle]');
 await expect(player).toHaveAttribute('data-chrome','visible');
 await settleAnimations(page);
 const now=Date.now();
 await page.clock.install({time:now});
 await page.clock.pauseAt(now+1000);
 await cycle.click();
 await expect(cycle).toHaveAttribute('data-player-cycle','playing');
 const morph=cycle.locator('[data-player-view-morph]');
 await page.clock.runFor(128);
 await expect(morph).toHaveCount(1);
 const box=(await cycle.boundingBox())!;
 await page.mouse.move(box.x+box.width/2,box.y+box.height/2);
 await page.mouse.down();
 await page.clock.runFor(96);
 await expect(morph).toHaveCount(0);
 await page.mouse.up();
 await expect(cycle).toHaveAttribute('data-player-cycle','queue');
});
test('header icon artwork centers match their equal button targets',async({page})=>{
 await page.goto('/?fixture=1&lyrics=1');await page.getByRole('button',{name:'Open lyrics',exact:true}).click();await page.keyboard.press('Tab');const measurements=await page.locator('.expanded-header-actions>button').evaluateAll(buttons=>buttons.map(button=>{const b=button.getBoundingClientRect(),svg=button.querySelector('svg')!,r=svg.getBoundingClientRect();return{w:b.width,h:b.height,dx:r.x+r.width/2-b.x-b.width/2,dy:r.y+r.height/2-b.y-b.height/2};}));for(const m of measurements){expect(m.w).toBe(44);expect(m.h).toBe(44);expect(Math.abs(m.dx)).toBeLessThan(.5);expect(Math.abs(m.dy)).toBeLessThan(.5);}
});
test('favorite celebration finishes, reduced motion is still, and Favorites can shuffle available songs',async({page})=>{
 await page.goto('/?fixture=1&lyrics=1');const heart=page.locator('.now-playing-title .track-favorite');await heart.click();await expect(heart).toHaveAttribute('aria-pressed','true');expect(await heart.locator('.heart-celebration').evaluate(e=>e.getAnimations({subtree:true}).length)).toBeGreaterThan(2);await expect.poll(()=>heart.locator('.heart-celebration').evaluate(e=>e.getAnimations({subtree:true}).length),{timeout:2000}).toBe(0);await page.emulateMedia({reducedMotion:'reduce'});await heart.click();expect(await heart.locator('.heart-motion').evaluate(e=>e.getAnimations().length)).toBe(0);await page.locator('.sidebar-favorites').click();await page.getByRole('button',{name:'Shuffle collection',exact:true}).click();const action=await page.evaluate(()=>(window as any).__musicosCalls.filter((c:any)=>c.command==='playback').at(-1)?.args.action);expect(action.type).toBe('play');expect(action.shuffle).toBe(true);
});
for(const[density,width]of[['compact',220],['wide',320]] as const)test(`${density} minimum includes a complete upcoming row`,async({page})=>{
 await page.addInitScript(d=>localStorage.setItem('musicos-fixture-preferences',JSON.stringify({mini_player_density:d})),density);await page.goto('/?fixture=1&lyrics=1');await page.getByRole('button',{name:'musicOS actions',exact:true}).click();await page.getByRole('menuitem',{name:'Mini Player',exact:true}).click();await page.setViewportSize({width,height:120});await page.getByRole('button',{name:'Open Up next',exact:true}).click();await page.waitForTimeout(220);const list=page.locator('.mini-queue-list'),row=list.locator('.queue-row').first(),a=await list.boundingBox(),b=await row.boundingBox();expect(a!.height).toBeGreaterThanOrEqual(24);expect(b!.y+b!.height).toBeLessThanOrEqual(a!.y+a!.height+.5);await expect(row).toContainText('Kazoo Sunrise');await page.screenshot({path:`out/player-polish-2026-10-31/mini-${density}-queue-final.png`});
});
