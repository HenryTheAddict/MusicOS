import {beforeEach,expect,it,vi} from 'vitest';
const {call}=vi.hoisted(()=>({call:vi.fn()}));
vi.mock('../src/bridge',()=>({call,errorText:String,native:false}));
import {currentExtensions,loadExtensions} from '../src/extensions/store';
beforeEach(()=>call.mockReset());
it('keeps the same list when nothing changed, so the app is not redrawn',async()=>{
 const empty=currentExtensions();
 call.mockResolvedValue({extensions:[]});await loadExtensions();
 expect(currentExtensions()).toBe(empty);
 call.mockResolvedValue({extensions:[{id:'a',enabled:true}]});await loadExtensions();
 const one=currentExtensions();expect(one).toHaveLength(1);
 call.mockResolvedValue({extensions:[{id:'a',enabled:true}]});await loadExtensions();
 expect(currentExtensions()).toBe(one);
 call.mockResolvedValue({extensions:[{id:'a',enabled:false}]});await loadExtensions();
 expect(currentExtensions()).not.toBe(one);
});
