import {test,expect} from '@playwright/test';
import {settleAnimations} from './support/ui';

for(const [preset,sceneClass] of [['beatPulse','beat-pulse-scene'],['movingIcons','moving-icons-scene']]){
 test(`${preset} keeps the textured backdrop visible without motion and honors Album colors`,async({page})=>{
  await page.emulateMedia({reducedMotion:'reduce'});
  await page.goto(`/visualizer-proof.html?lyrics=timed&${preset}=1`);
  await page.getByRole('button',{name:'Open visualizer'}).click();
  await page.mouse.move(400,100);
  const scene=page.locator(`.${sceneClass}`);
  const player=page.getByRole('dialog',{name:'Music player'});
  const glyph=scene.locator('.beat-pulse-cell,.moving-icons-cell').first();
  const tone=await player.evaluate(el=>getComputedStyle(el).getPropertyValue('--visualizer-source'));
  const neutralGlyph=await glyph.evaluate(el=>getComputedStyle(el).color);
  await expect(scene).toHaveCSS('background-image',/radial-gradient.*radial-gradient.*linear-gradient/);
  await expect(scene).toHaveCSS('animation-name','none');
  await expect(scene).toHaveCSS('transition-duration','0s');
  const grain=()=>scene.evaluate(el=>{
   const layer=getComputedStyle(el,'::before');
   return {image:layer.backgroundImage,animation:layer.animationName,pointerEvents:layer.pointerEvents};
  });
  const texture=await grain();
  expect(texture).toEqual({image:expect.stringMatching(/^url\(/),animation:'none',pointerEvents:'none'});
  const original=await scene.evaluate(el=>getComputedStyle(el).backgroundImage);
  await page.getByRole('button',{name:'Visualizer options',exact:true}).click();
  const albumColors=page.getByRole('switch',{name:'Album colors'});
  await albumColors.setChecked(true);
  await expect(scene).not.toHaveCSS('background-image',original);
  await expect(player).not.toHaveCSS('--visualizer-source',tone);
  await expect(glyph).not.toHaveCSS('color',neutralGlyph);
  const colors=await player.evaluate(el=>{
   const probe=document.createElement('i');
   el.append(probe);
   const resolve=(token:string)=>{
    probe.style.color=`var(${token})`;
    return getComputedStyle(probe).color;
   };
   const tones=['--visualizer-surface','--visualizer-control'].map(resolve);
   probe.remove();
   return tones;
  });
  const backdrop=await scene.evaluate(el=>getComputedStyle(el).backgroundImage);
  for(const color of colors)expect(backdrop).toContain(color);
  expect(await grain()).toEqual(texture);
  await albumColors.setChecked(false);
  await expect(scene).toHaveCSS('background-image',original);
  await expect(player).toHaveCSS('--visualizer-source',tone);
  await expect(glyph).toHaveCSS('color',neutralGlyph);
 });

 test(`${preset} drifts at rest, swells with playback and stops moving in Reduced Motion`,async({page})=>{
  await page.goto(`/visualizer-proof.html?lyrics=timed&${preset}=1`);
  await page.getByRole('button',{name:'Open visualizer'}).click();
  await settleAnimations(page);
  const scene=page.locator(`.${sceneClass}`);
  const drift=scene.locator('.icon-scene-drift');
  const swells=()=>drift.evaluate(el=>Number((el as HTMLElement).style.getPropertyValue('--icon-drift-swell')));
  const blob=()=>drift.evaluate(el=>{
   const style=getComputedStyle(el,'::before');
   return {animation:style.animationName,transform:style.transform};
  });
  const resting=await blob();
  expect(resting.animation).toBe('icon-drift');
  expect(await swells()).toBe(0);
  await expect.poll(async()=>(await blob()).transform).not.toBe(resting.transform);
  await expect(drift).toHaveCSS('opacity','0.62');
  await page.mouse.move(300,120);
  await page.getByRole('button',{name:'Play',exact:true}).click();
  await expect.poll(swells).toBeGreaterThan(.25);
  const pulse=scene;
  const pulses=()=>pulse.evaluate(el=>Number((el as HTMLElement).style.getPropertyValue('--icon-backdrop-pulse')));
  await expect.poll(pulses).toBeGreaterThan(.3);
  const range=await pulse.evaluate(el=>new Promise<number>(resolve=>{
   let low=1,high=0;const start=performance.now();
   const sample=(now:number)=>{
    const value=Number((el as HTMLElement).style.getPropertyValue('--icon-backdrop-pulse'));
    low=Math.min(low,value);high=Math.max(high,value);
    if(now-start<2000)requestAnimationFrame(sample);else resolve(high-low);
   };
   requestAnimationFrame(sample);
  }));
  expect(range).toBeGreaterThan(.25);
  const cell=scene.locator('.beat-pulse-cell,.moving-icons-cell').first();
  const scales=await cell.evaluate(el=>new Promise<number>(resolve=>{
   let high=1;const start=performance.now();
   const sample=(now:number)=>{
    high=Math.max(high,Number(getComputedStyle(el).scale)||1);
    if(now-start<2000)requestAnimationFrame(sample);else resolve(high);
   };
   requestAnimationFrame(sample);
  }));
  expect(scales).toBeGreaterThan(1.03);
  expect(await scene.locator('.beat-pulse-cell,.moving-icons-cell').first().evaluate(el=>getComputedStyle(el,'::before').content)).toBe('none');
  await expect(drift).not.toHaveCSS('transform','matrix(1, 0, 0, 1, 0, 0)');
  await expect(drift).not.toHaveCSS('opacity','0.62');
  await page.mouse.move(320,120);
  await page.getByRole('button',{name:'Pause',exact:true}).click();
  await expect.poll(swells).toBe(0);
  await expect.poll(pulses).toBe(0);
  await expect(drift).toHaveCSS('opacity','0.62');
  expect((await blob()).animation).toBe('icon-drift');
  await page.emulateMedia({reducedMotion:'reduce'});
  await page.getByRole('button',{name:'Play',exact:true}).click();
  await expect.poll(blob).toEqual({animation:'none',transform:'none'});
  await expect.poll(swells).toBe(0);
  await expect(drift).toHaveCSS('opacity','0.62');
  expect(await scene.evaluate(el=>getComputedStyle(el,'::before').animationName)).toBe('none');
 });
}

test('real word timing drives a continuous fill with room for its glow',async({page})=>{
 await page.goto('/visualizer-proof.html?lyrics=timed&lyricsCase=words');await page.getByRole('button',{name:'Open visualizer'}).click();await page.keyboard.press('Meta+b');await page.keyboard.press('Meta+b');
 await page.mouse.move(300,120);const player=page.locator('.expanded-player');await expect(player.locator('.lyric-word')).not.toHaveCount(0);
 await player.getByRole('button',{name:'Play',exact:true}).click();const word=player.locator('.lyric-word[data-word-active=true]').first();await expect(word).toBeVisible();
 await expect.poll(async()=>parseFloat(await word.evaluate(el=>el.style.getPropertyValue('--word-progress')))).toBeGreaterThan(5);
 const layer=player.locator('.lyric-glow-layer');await expect(layer).toHaveAttribute('aria-hidden','true');expect(await layer.evaluate(el=>(el as HTMLElement).inert&&!el.closest('.lyrics-lines,.lyrics-pane'))).toBe(true);await expect(layer).toHaveCSS('overflow','visible');await expect(layer).toHaveCSS('pointer-events','none');
 expect(await word.locator('..').evaluate(el=>getComputedStyle(el).overflow)).toBe('visible');
 await player.getByRole('button',{name:'Pause',exact:true}).click();const stopped=await word.evaluate(el=>el.style.getPropertyValue('--word-progress'));await page.waitForTimeout(160);expect(await word.evaluate(el=>el.style.getPropertyValue('--word-progress'))).toBe(stopped);
 await page.screenshot({path:'out/expressive-player-word-glow.png'});
});

test('acknowledged song notices stay horizontally centered with bounded artwork outside the visualizer',async({page})=>{
 await page.route('**/src/fixtures.ts*',async route=>{const response=await route.fetch();await route.fulfill({response,body:(await response.text()).replace('let player = { ...emptyPlayback };','let player = {...emptyPlayback,track:tracks[0],queue:[tracks[0],tracks[1],tracks[2]],queue_index:0,queue_entry_ids:[71,72,73],position:30};')});});
 await page.setViewportSize({width:1280,height:800});
 await page.goto('/?fixture=1');
 await page.getByRole('button',{name:'Open lyrics',exact:true}).click();
 const dialog=page.getByRole('dialog',{name:'Music player'});
 await expect(dialog).toBeVisible();
 await page.mouse.move(400,200);
 await dialog.getByRole('button',{name:'Next track',exact:true}).click();
 const notice=dialog.locator('.song-change-notice');
 await expect(notice).toHaveAttribute('data-visible','true');
 await expect(notice).toContainText('Now playing');
 await expect(notice.locator('img')).toBeVisible();
 const box=await notice.locator('img').boundingBox();
 expect(box!.width).toBeCloseTo(44,2);
 expect(box!.height).toBeCloseTo(44,2);
 await expect.poll(async()=>{
  const p=await dialog.boundingBox(),n=await notice.boundingBox();
  return Math.abs((n!.x+n!.width/2)-(p!.x+p!.width/2));
 }).toBeLessThan(1.5);
 await page.waitForTimeout(250);
 expect(await notice.evaluate(el=>el.getAnimations({subtree:true}).filter(a=>a.playState==='running').length)).toBe(0);
 // Verify centering in a compact window as well.
 await page.setViewportSize({width:480,height:480});
 await dialog.getByRole('button',{name:'Next track',exact:true}).click();
 await expect(notice).toHaveAttribute('data-visible','true');
 await expect.poll(async()=>{
  const p=await dialog.boundingBox(),n=await notice.boundingBox();
  return Math.abs((n!.x+n!.width/2)-(p!.x+p!.width/2));
 }).toBeLessThan(1.5);
});

test('visualizer options stay compact in a short window',async({page})=>{
 await page.setViewportSize({width:720,height:480});await page.goto('/visualizer-proof.html?lyrics=timed');await page.getByRole('button',{name:'Open visualizer'}).click();await page.mouse.move(300,120);await page.getByRole('button',{name:'Visualizer options',exact:true}).click();
 const dialog=page.getByRole('dialog',{name:'Visualizer',exact:true}),box=await dialog.boundingBox();expect(box!.width).toBeLessThanOrEqual(354);expect(box!.height).toBeLessThan(400);expect(box!.y).toBeGreaterThanOrEqual(0);await page.screenshot({path:'out/expressive-visualizer-options.png'});
});

test('description-free album controls align with the artwork bottom',async({page})=>{
 await page.goto('/?fixture=1');await page.getByRole('button',{name:'Albums',exact:true}).click();await page.getByRole('button',{name:'Open Teacup Parade',exact:true}).click();
 const hero=page.locator('.album-hero');await expect(hero).toBeVisible();await expect(hero.locator('.album-description')).toHaveCount(0);
 await expect.poll(async()=>{const art=await hero.locator('.album-artwork-stage').boundingBox(),actions=await hero.locator('.album-footer').boundingBox();return Math.abs(art!.y+art!.height-actions!.y-actions!.height);}).toBeLessThan(2);await page.screenshot({path:'out/expressive-album-footer.png'});
});

test('welcome setup keeps footer and identity fields usable in a square window',async({page})=>{
 await page.setViewportSize({width:480,height:480});await page.goto('/?fixture=1');await page.getByRole('button',{name:'Choose section',exact:true}).click();await page.getByRole('menuitem',{name:'Settings',exact:true}).click();await page.getByRole('tab',{name:'General',exact:true}).click();await page.getByRole('button',{name:'Open welcome setup',exact:true}).click();
 const setup=page.getByRole('dialog',{name:'Appearance'});
 await expect(setup.getByRole('textbox',{name:/Your name/})).toBeInViewport();
 await expect(setup.getByRole('button',{name:'Continue',exact:true})).toBeInViewport();
 await setup.getByRole('button',{name:'Continue',exact:true}).click();
 await expect(page.getByRole('dialog',{name:'Music folders'}).getByRole('button',{name:'Open my library',exact:true})).toBeInViewport();
 expect(await page.locator('.onboarding').evaluate(el=>el.scrollWidth<=el.clientWidth)).toBe(true);
 await page.screenshot({path:'out/expressive-welcome-square.png'});
});


test('a real word end clears its highlight and glow during a vocal gap',async({page})=>{
 await page.goto('/visualizer-proof.html?lyrics=timed&lyricsCase=wordgap');await page.getByRole('button',{name:'Open visualizer'}).click();await page.keyboard.press('Meta+b');await page.keyboard.press('Meta+b');await page.mouse.move(300,120);
 const player=page.locator('.expanded-player');await expect(player.locator('.lyrics-lines .lyric-word')).not.toHaveCount(0);await player.getByRole('button',{name:'Play',exact:true}).click();
 await page.waitForTimeout(260);await expect(player.locator('.lyrics-lines .lyric-word[data-word-active=true]')).toHaveCount(0);
 await expect.poll(()=>player.locator('.lyric-glow-clone .lyric-word').evaluateAll(words=>words.some(word=>Number(getComputedStyle(word).opacity)>0))).toBe(false);
 await player.getByRole('button',{name:'Pause',exact:true}).click();await page.keyboard.press('Escape');await expect(page.locator('.lyric-glow-layer')).toHaveCount(0);
});

test('RTL glyphs and detached glow share exact wrapping, then clean up in Reduced Motion',async({page})=>{
 try{
 await page.addInitScript(()=>{
  const animate=Element.prototype.animate;
  Element.prototype.animate=function(frames,options){const animation=animate.call(this,frames,options);if(this.matches('.expanded-lyrics-view')){animation.pause();animation.currentTime=0;}return animation;};
 });
 await page.setViewportSize({width:480,height:480});await page.goto('/visualizer-proof.html?lyrics=timed&lyricsCase=rtlwords');await page.getByRole('button',{name:'Open visualizer'}).click();await page.keyboard.press('Meta+b');await page.keyboard.press('Meta+b');await page.mouse.move(300,120);
 const player=page.locator('.expanded-player');await expect(player.locator('.lyrics-lines .lyric-word')).not.toHaveCount(0);await player.getByRole('button',{name:'Play',exact:true}).click();await page.waitForTimeout(80);await player.getByRole('button',{name:'Pause',exact:true}).click();
 const line=player.locator('.lyrics-lines .lyric-line[data-current=true]'),clone=player.locator('.lyric-glow-clone');await expect(clone).toHaveCount(1);expect(await line.textContent()).toBe('مرحباً  بالعالم — هنا');expect(await clone.textContent()).toBe(await line.textContent());
 await player.locator('.expanded-lyrics-view').evaluate(el=>el.getAnimations().find(animation=>animation.id==='player-view-handoff')!.finish());
 await expect.poll(()=>player.evaluate(el=>{const a=el.querySelector('.lyrics-lines .lyric-line[data-current=true]')!.getBoundingClientRect(),b=el.querySelector('.lyric-glow-clone')!.getBoundingClientRect();return Math.max(Math.abs(a.x-b.x),Math.abs(a.y-b.y),Math.abs(a.height-b.height));})).toBeLessThan(.15);
 expect(await line.evaluate(el=>getComputedStyle(el).fontWeight)).toBe('600');expect(await line.evaluate(el=>getComputedStyle(el).webkitTextStrokeWidth)).toBe('0px');
 const viewport=player.locator('.lyrics-lines');await viewport.evaluate(el=>{el.scrollTop+=25;});await page.waitForTimeout(50);const moved=await line.boundingBox(),glow=await clone.boundingBox();expect(Math.abs(moved!.y-glow!.y)).toBeLessThan(.15);
 await page.addStyleTag({content:':root[data-native-visualizer=true] body{background:#101820!important}.app-shell{visibility:hidden}'});await page.screenshot({path:'out/lyric-glow-rtl.png'});await page.emulateMedia({reducedMotion:'reduce'});await expect(clone).toHaveCount(0);await page.keyboard.press('Escape');await expect(page.locator('.lyric-glow-layer')).toHaveCount(0);
 }catch(error){
  console.error('RTL glow geometry',JSON.stringify(await page.evaluate(()=>({devicePixelRatio,fontsStatus:document.fonts.status,elements:['.lyrics-lines .lyric-line[data-current=true]','.lyric-glow-clone','.lyrics-lines','.lyric-glow-layer','.expanded-player'].map(selector=>{const el=document.querySelector<HTMLElement>(selector);if(!el)return {selector,missing:true};const rect=el.getBoundingClientRect(),style=getComputedStyle(el);return {selector,rect:Object.fromEntries(['x','y','width','height'].map(key=>[key,rect[key as 'x'|'y'|'width'|'height'].toFixed(4)])),fontFamily:style.fontFamily,fontSize:style.fontSize,fontWeight:style.fontWeight,lineHeight:style.lineHeight,transform:style.transform,position:style.position,top:style.top,left:style.left,scrollTop:el.scrollTop,inline:el.getAttribute('style')};})})),null,2));
  const session=await page.context().newCDPSession(page);
  try{
   await session.send('DOM.enable');await session.send('CSS.enable');
   const {root}=await session.send('DOM.getDocument');
   const {nodeIds}=await session.send('DOM.querySelectorAll',{nodeId:root.nodeId,selector:'.lyrics-lines .lyric-line[data-current=true],.lyrics-lines .lyric-line[data-current=true] .lyric-word,.lyric-glow-clone,.lyric-glow-clone .lyric-word'});
   console.error('RTL glow rendered fonts',JSON.stringify(await Promise.all(nodeIds.map(async nodeId=>({nodeId,...await session.send('CSS.getPlatformFontsForNode',{nodeId})}))),null,2));
  }finally{await session.detach();}
  throw error;
 }
});


test('visualizer keeps the scene transparent behind its lyrics and pauses',async({page})=>{
 await page.goto('/visualizer-proof.html?lyrics=timed');
 await page.getByRole('button',{name:'Open visualizer',exact:true}).click();
 await page.keyboard.press('Meta+b');await page.keyboard.press('Meta+b');await page.mouse.move(300,120);
 const player=page.locator('.expanded-player[data-visualizer=true]');
 await expect(player).toHaveCSS('--visualizer-source','rgb(222, 167, 43)');
 await expect(player.locator('.expanded-player-dock')).toHaveCSS('background-image','none');
 await expect(player.locator('.lyrics-pane[data-variant=visualizer]')).toHaveCSS('background-image','none');
 const scrim=await player.evaluate(node=>{
  const column=node.querySelector('.lyrics-pane[data-variant=visualizer]')!;
  const full=getComputedStyle(node,'::before');
  return {background:full.backgroundImage,column:getComputedStyle(column,'::before').backgroundImage};
 });
 expect(scrim.background).toBe('none');
 expect(scrim.column).toBe('none');
 await page.screenshot({path:'out/musicos-polish-visualizer.png'});
});

test('visualizer uses only a progress bar during long lyric breaks',async({page})=>{
 await page.goto('/visualizer-proof.html?lyrics=timed&lyricsCase=intro');
 await page.getByRole('button',{name:'Open visualizer'}).click();
 await page.keyboard.press('Meta+b');await page.keyboard.press('Meta+b');
 const pane=page.locator('.lyrics-pane[data-variant=visualizer]');
 await expect(pane).toHaveAttribute('data-lyric-pause','true');
 const bar=pane.getByRole('progressbar',{name:'Instrumental break progress'});
 await expect(bar).toBeVisible();
 await expect(pane.locator('.lyric-line[data-in-window=true]')).toBeHidden();
 await page.getByRole('button',{name:'Play',exact:true}).click();
 await expect.poll(async()=>Number(await bar.getAttribute('value'))).toBeGreaterThan(0);
});

test('Beat Pulse morphs the SVG on a downbeat and clears it when paused',async({page})=>{
  await page.goto('/visualizer-proof.html?lyrics=timed&beatPulse=1');
  await page.getByRole('button',{name:'Open visualizer'}).click();
  await settleAnimations(page);
  await page.mouse.move(300,120);
  const grid=page.locator('.beat-pulse-grid');
  await grid.evaluate(el=>{
   const observer=new MutationObserver(()=>{
    const path=el.querySelector('.beat-pulse-morph[data-morphing=true] path')?.getAttribute('d');
    if(path&&/^M.+L/.test(path)){
     el.setAttribute('data-observed-morph',path);
     observer.disconnect();
    }
   });
   observer.observe(el,{subtree:true,attributes:true,attributeFilter:['data-morphing']});
  });
  await page.getByRole('button',{name:'Play',exact:true}).click();
  await expect(grid).toHaveAttribute('data-observed-morph',/^M.+L/);
  await page.mouse.move(320,120);
  await page.getByRole('button',{name:'Pause',exact:true}).click();
  await expect(grid.locator('.beat-pulse-morph[data-morphing=true]')).toHaveCount(0);
 });

test('Moving Icons interpolates SVG paths and settles on the destination glyph',async({page})=>{
 await page.goto('/visualizer-proof.html?lyrics=timed&movingIcons=1');
 await page.getByRole('button',{name:'Open visualizer'}).click();
 await settleAnimations(page);
 const player=page.getByRole('dialog',{name:'Music player'});
 const cell=player.locator('.moving-icons-cell').first();
 const morph=cell.locator('.moving-icons-morph');
 const source=cell.locator('[data-icon=Album]');
 const destination=cell.locator('[data-icon=Song]');
 await expect(source).toBeVisible();
 await expect(destination).toBeHidden();
 await cell.evaluate(el=>{
  let previous:string|null=null;
  const observer=new MutationObserver(()=>{
   const path=el.querySelector('.moving-icons-morph path')?.getAttribute('d');
   if(!path)return;
   if(previous&&previous!==path){
    el.setAttribute('data-observed-morph',path);
    observer.disconnect();
   }else previous=path;
  });
  observer.observe(el,{childList:true,attributes:true,subtree:true,attributeFilter:['d']});
 });
 await page.mouse.move(300,120);
 await player.getByRole('button',{name:'Play',exact:true}).click();
 await expect(cell).toHaveAttribute('data-observed-morph',/^M.+L/);
 await expect(destination).toBeVisible();
 await expect(source).toBeHidden();
 await expect(morph.locator('svg')).toHaveCount(0);
 await page.mouse.move(320,120);
 const pause=player.getByRole('button',{name:'Pause',exact:true});
 const settling=await pause.evaluate(button=>new Promise<string[]>(resolve=>{
  const scene=document.querySelector('.moving-icons-scene')!;
  const watchMorph=new MutationObserver(()=>{
   const active=scene.querySelector('.moving-icons-morph[data-morphing]');
   const selected=active?.parentElement?.querySelector<HTMLElement>('.moving-icons-glyph:nth-child(2)');
   if(!selected||!active?.querySelector('svg'))return;
   watchMorph.disconnect();
   getComputedStyle(selected).translate;
   const watchPause=new MutationObserver(()=>{
    if(!scene.hasAttribute('data-settling'))return;
    watchPause.disconnect();
    resolve(selected.getAnimations().flatMap(animation=>animation instanceof CSSTransition?[animation.transitionProperty]:[]).sort());
   });
   watchPause.observe(scene,{attributes:true,attributeFilter:['data-settling']});
   (button as HTMLButtonElement).click();
  });
  watchMorph.observe(scene,{attributes:true,subtree:true,attributeFilter:['data-morphing']});
 }));
 expect(settling).toContain('translate');
 await expect(player.locator('.moving-icons-morph svg')).toHaveCount(0);
});

test('Moving Icons grows and shrinks the closing segment of mixed SVG contours',async({page})=>{
 await page.goto('/visualizer-proof.html?lyrics=timed&movingIcons=1');
 await page.getByRole('button',{name:'Open visualizer'}).click();
 const cell=page.locator('.moving-icons-cell').first();
 const segments=await cell.evaluate(async(el,moduleUrl)=>{
  const {prepareSvgMorph}=await import(moduleUrl) as typeof import('../src/svgMorph');
  const album=el.querySelector('[data-icon=Album]')!.innerHTML;
  const song=el.querySelector('[data-icon=Song]')!.innerHTML;
  const host=document.createElement('i');
  el.append(host);
  try{
   return [[song,album],[album,song]].map(([from,to])=>{
    const render=prepareSvgMorph(host,from,to,320)!;
    return [0,160,320].map(now=>{
     render(now);
     const d=host.querySelector('path')!.getAttribute('d')!;
     const points=Array.from(d.matchAll(/[ML]([\d.-]+),([\d.-]+)/g),match=>match.slice(1).map(Number));
     const [a,b]=points.slice(-2);
     const [first]=points;
     return {closedCommand:d.endsWith('Z'),length:Math.hypot(a[0]-b[0],a[1]-b[1]),endGap:Math.hypot(first[0]-b[0],first[1]-b[1])};
    });
   });
  }finally{host.remove();}
 },'/src/svgMorph.ts');
 for(const segment of segments.flat())expect(segment.closedCommand).toBe(false);
 const [[open,closing,closed],[reverseClosed,opening,reverseOpen]]=segments;
 expect(open.length).toBe(0);
 expect(closing.length).toBeGreaterThan(0);
 expect(closed.length).toBeGreaterThan(closing.length);
 expect(closed.endGap).toBe(0);
 expect(reverseClosed.length).toBeCloseTo(closed.length);
 expect(reverseClosed.endGap).toBe(0);
 expect(opening.length).toBeCloseTo(closing.length);
 expect(reverseOpen.length).toBe(0);
});

for(const {preset,scene,cell,property,rest} of [
 {preset:'beatPulse',scene:'.beat-pulse-grid',cell:'.beat-pulse-cell',property:'--beat-glow',rest:'0'},
 {preset:'movingIcons',scene:'.moving-icons-scene',cell:'.moving-icons-cell',property:'--moving-sway',rest:''},
]){
 test(`${preset} animates during playback, settles on pause and stays still with Reduced Motion`,async({page})=>{
  await page.goto(`/visualizer-proof.html?lyrics=timed&${preset}=1`);
  await page.getByRole('button',{name:'Open visualizer'}).click();
  await settleAnimations(page);
  const player=page.getByRole('dialog',{name:'Music player'});
  const grid=page.locator(scene),first=grid.locator(cell).first();
  const drive=()=>first.evaluate((el,name)=>(el as HTMLElement).style.getPropertyValue(name),property);
  await page.mouse.move(300,120);
  await player.getByRole('button',{name:'Play',exact:true}).click();
  await expect.poll(drive).not.toBe(rest);
  await page.waitForTimeout(650);
  const live=await drive();
  await expect.poll(drive).not.toBe(live);
  const pause=player.getByRole('button',{name:'Pause',exact:true});
  await page.mouse.move(320,120);
  await expect(await pause.evaluate((button,{scene,cell})=>{
   const target=document.querySelector(`${scene} ${cell}`)!;
   return new Promise<boolean>(resolve=>{
    const observer=new MutationObserver(()=>{
     if(!target.closest('[data-settling]'))return;
     observer.disconnect();
     resolve(target.getAnimations({subtree:true}).some(animation=>animation instanceof CSSTransition&&animation.transitionProperty==='opacity'&&animation.effect?.getTiming().duration===180));
    });
    observer.observe(target.parentElement!.closest(scene)!,{attributes:true});
    (button as HTMLButtonElement).click();
   });
  },{scene,cell})).toBe(true);
  await settleAnimations(page);
  await expect.poll(drive).toBe(rest);
  await page.emulateMedia({reducedMotion:'reduce'});
  await player.getByRole('button',{name:'Play',exact:true}).click();
  await settleAnimations(page);
  await expect.poll(drive).toBe(rest);
  expect(await grid.evaluate(el=>el.getAnimations({subtree:true}).length)).toBe(0);
 });
}
