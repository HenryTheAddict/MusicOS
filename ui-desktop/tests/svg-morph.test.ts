import {expect,it} from 'vitest';
import {interpolateColor} from '../src/svgMorph';

it('converts computed sRGB colors to RGB channels and keeps alpha',()=>{
 expect(interpolateColor('color(srgb 0.912941 0.588549 0.34651)','rgb(0,0,0)',0)).toBe('rgb(233,150,88)');
 expect(interpolateColor('color(srgb 1 0.5 0 / 0.25)','rgba(0,128,255,0.75)',.5)).toBe('rgba(128,128,128,0.5)');
});

it('keeps legacy RGB and RGBA interpolation working',()=>{
 expect(interpolateColor('rgb(0, 20, 40)','rgb(20 40 60)',.5)).toBe('rgb(10,30,50)');
 expect(interpolateColor('rgba(0, 20, 40, 0.5)','rgb(20, 40, 60)',.5)).toBe('rgba(10,30,50,0.75)');
});

it('switches unsupported paints without interpreting their contents as RGB',()=>{
 expect(interpolateColor('none','url("#paint-42")',.25)).toBe('none');
 expect(interpolateColor('','url("#paint-42")',.75)).toBe('url("#paint-42")');
});
