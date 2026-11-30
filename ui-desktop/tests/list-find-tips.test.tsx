import {cleanup,fireEvent,render,within} from '@testing-library/react';
import {afterEach,expect,test,vi} from 'vitest';
import ListFind from '../src/ListFind';

afterEach(cleanup);

test('Artists Find tips only advertise filters that can match artists',()=>{
 const view=within(render(<ListFind open focusRequest={0} value="" context="Artists" count={3} total={3} unit="artist" onChange={vi.fn()} onClose={vi.fn()}/>).container);
 fireEvent.click(view.getByRole('button',{name:'Tips'}));
 const tips=within(view.getByRole('region',{name:'Find tips'}));
 expect(tips.getByRole('button',{name:/artist:Moonspindle/})).toBeInTheDocument();
 expect(tips.queryByRole('button',{name:/album:|year:|is:/})).not.toBeInTheDocument();
});
