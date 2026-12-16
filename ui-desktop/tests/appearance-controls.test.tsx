import {fireEvent,render,screen,within} from '@testing-library/react';
import {expect,test,vi} from 'vitest';
import AppearanceControls from '../src/AppearanceControls';
import {defaultPreferences} from '../src/bridge';

test('presets, exact accents and sliders update only the draft until it is saved',()=>{
 const onChange=vi.fn();
 render(<AppearanceControls preferences={defaultPreferences} onChange={onChange}/>);
 const opener=screen.getByRole('button',{name:'New theme'});
 fireEvent.click(opener);
 const editor=within(screen.getByRole('form',{name:'Create custom theme'}));
 const name=editor.getByRole('textbox',{name:'Theme name'});
 const hex=editor.getByRole('textbox',{name:'Accent hex code'});
 const picker=editor.getByLabelText('Custom accent');
 const save=editor.getByRole('button',{name:'Save theme'});
 const violet=editor.getByRole('button',{name:'Violet'});

 fireEvent.change(name,{target:{value:'  Dusk  '}});
 fireEvent.click(violet);
 expect(violet).toHaveAttribute('aria-pressed','true');
 expect(picker).toHaveValue('#7953b7');
 expect(hex).toHaveValue('#7953B7');

 fireEvent.change(hex,{target:{value:'#123'}});
 fireEvent.blur(hex);
 expect(hex).toHaveAttribute('aria-invalid','true');
 expect(save).toBeDisabled();
 expect(picker).toHaveValue('#7953b7');
 fireEvent.submit(screen.getByRole('form'));
 expect(onChange).not.toHaveBeenCalled();

 fireEvent.change(hex,{target:{value:'1A2B3C'}});
 fireEvent.blur(hex);
 expect(hex).toHaveValue('#1A2B3C');
 expect(violet).toHaveAttribute('aria-pressed','false');
 expect(picker).toHaveValue('#1a2b3c');
 fireEvent.change(editor.getByRole('slider',{name:'Theme saturation'}),{target:{value:'125'}});
 fireEvent.change(editor.getByRole('slider',{name:'Theme surface tint'}),{target:{value:'30'}});
 fireEvent.click(editor.getByRole('button',{name:'Dark'}));
 expect(onChange).not.toHaveBeenCalled();

 fireEvent.click(save);
 expect(onChange).toHaveBeenCalledTimes(1);
 const [saved]=onChange.mock.calls[0];
 expect(saved.custom_themes).toEqual([{id:saved.active_custom_theme,name:'Dusk',accent:'#1a2b3c',saturation:125,tint:30}]);
 expect(saved.appearance).toEqual(defaultPreferences.appearance);
 expect(opener).toHaveFocus();
});
