import {test,expect} from '@playwright/test';

for(const theme of ['light','dark'] as const){
 test(`Beat Pulse keeps the Sketch Playlist rows aligned in ${theme} mode`,async({page})=>{
  await page.emulateMedia({colorScheme:theme,reducedMotion:'no-preference'});
  await page.goto(`/visualizer-proof.html?lyrics=timed&beatPulse=1&theme=${theme}`);
  await page.getByRole('button',{name:'Open visualizer'}).click();
  await page.mouse.move(400,100);
  const cell=page.locator('.beat-pulse-cell').nth(3);
  const mark=cell.locator('[data-icon=Playlist]');
  await expect(mark).toHaveAttribute('data-beat-selected','true');
  await expect(mark.locator('svg')).toHaveAttribute('viewBox','0 0 32 32');
  const sample=()=>mark.evaluate(el=>{
   const shapes=Array.from(el.querySelectorAll('svg > g > :is(path,line)'));
   return {
    pulse:Number(getComputedStyle(el).getPropertyValue('--beat-glow')),
    transforms:shapes.map(shape=>getComputedStyle(shape).transform),
    strokes:shapes.map(shape=>getComputedStyle(shape).stroke),
   };
  });
  const rest=await sample();
  expect(rest.pulse).toBe(0);
  expect(rest.strokes).toHaveLength(6);
  expect(rest.strokes[0]).not.toBe('none');
  expect(new Set(rest.strokes).size).toBe(1);

  await page.getByRole('button',{name:'Play',exact:true}).click();
  await expect.poll(async()=>(await sample()).pulse).toBeGreaterThan(.1);
  const peak=await sample();
  expect(peak.transforms).toEqual(Array(6).fill('none'));
  expect(peak.strokes).toEqual(rest.strokes);

  await page.emulateMedia({reducedMotion:'reduce'});
  await expect.poll(sample).toEqual({...rest,transforms:Array(6).fill('none')});
  await expect(cell).toHaveCSS('transition-duration','0s');
  await expect(cell).toHaveCSS('scale','none');
 });
}
