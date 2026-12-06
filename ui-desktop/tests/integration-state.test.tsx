vi.mock('../src/AppleEnrichment',()=>({default:()=>null}));
import {cleanup,fireEvent,render,screen,waitFor} from '@testing-library/react';
import {afterEach,expect,it,vi} from 'vitest';
import type {IntegrationStatus} from '../src/types';
const mocks=vi.hoisted(()=>({active:true,call:vi.fn()}));
vi.mock('../src/ViewScope',()=>({useViewActive:()=>mocks.active}));
vi.mock('../src/components',()=>({Icon:()=>null}));
vi.mock('../src/bridge',()=>({call:mocks.call,native:true,errorText:String}));
vi.mock('../src/ICloudSync',()=>({default:()=>null}));
import BetaIntegrations from '../src/BetaIntegrations';
const status:IntegrationStatus={config:{discord_enabled:false,discord_client_id:'123',lastfm_enabled:false,lastfm_username:null},discord:'Off',lastfm:'Off',queued:0};
afterEach(()=>{cleanup();mocks.active=true;mocks.call.mockReset();});
it('retains a non-secret application ID draft across inactive visits',async()=>{
 mocks.call.mockResolvedValue(status);const view=render(<BetaIntegrations/>);await waitFor(()=>expect(screen.getByLabelText('Application ID')).toHaveValue('123'));fireEvent.change(screen.getByLabelText('Application ID'),{target:{value:'987'}});mocks.active=false;view.rerender(<BetaIntegrations/>);mocks.active=true;view.rerender(<BetaIntegrations/>);await waitFor(()=>expect(screen.getByLabelText('Application ID')).toHaveValue('987'));
});
it('recovers controls when an acknowledged action finishes while its page is inactive',async()=>{
 let finish:(value:unknown)=>void=()=>{};mocks.call.mockImplementation((command:string)=>command==='integration_status'?Promise.resolve(status):new Promise(resolve=>{finish=resolve;}));const view=render(<BetaIntegrations/>);const toggle=await screen.findByRole('switch',{name:'Discord presence'});await waitFor(()=>expect(toggle).not.toBeDisabled());fireEvent.click(toggle);expect(toggle).toBeDisabled();mocks.active=false;view.rerender(<BetaIntegrations/>);finish({status:{...status,config:{...status.config,discord_enabled:true}}});await waitFor(()=>expect(mocks.call).toHaveBeenCalledWith('integration_action',expect.anything()));await new Promise(resolve=>setTimeout(resolve,0));mocks.active=true;view.rerender(<BetaIntegrations/>);await waitFor(()=>expect(toggle).not.toBeDisabled());
});
it('finishes Last.fm sign-in on its own after browser approval',async()=>{
 let approved=false;const connected={...status,config:{...status.config,lastfm_username:'listener'},lastfm:'Connected'};
 mocks.call.mockImplementation((command:string,args?:{request?:{action:string}})=>{if(command==='integration_status')return Promise.resolve(status);if(command==='open_provider')return Promise.resolve();const action=args?.request?.action;if(action==='authorize')return Promise.resolve({status,auth_url:'https://www.last.fm/api/auth'});if(action==='finish_authorization')return approved?Promise.resolve({status:connected}):Promise.reject(new Error('not yet'));return Promise.resolve({status});});
 render(<BetaIntegrations/>);fireEvent.change(await screen.findByLabelText('API key'),{target:{value:'a'.repeat(32)}});fireEvent.change(screen.getByLabelText('Shared secret'),{target:{value:'b'.repeat(32)}});
 const authorize=screen.getByRole('button',{name:/Authorize musicOS/});await waitFor(()=>expect(authorize).not.toBeDisabled());fireEvent.click(authorize);
 await screen.findByText(/Connecting finishes here automatically/);await waitFor(()=>{window.dispatchEvent(new Event('focus'));expect(mocks.call).toHaveBeenCalledWith('integration_action',{request:{action:'finish_authorization'}});});
 const disconnect={name:/Disconnect & clear queued listens/};expect(screen.queryByRole('button',disconnect)).toBeNull();approved=true;await waitFor(()=>{window.dispatchEvent(new Event('focus'));expect(screen.getByRole('button',disconnect)).toBeInTheDocument();});
});
it('keeps Disconnect available while an expired Last.fm session waits to reconnect',async()=>{
 mocks.call.mockResolvedValue({...status,config:{...status.config,lastfm_username:'listener',lastfm_enabled:true},lastfm_reconnect:true,queued:5});
 render(<BetaIntegrations/>);await screen.findByText(/Reconnect needed · listens kept/);
 expect(screen.getByRole('button',{name:/Disconnect & clear queued listens/})).toBeInTheDocument();expect(screen.getByText('Reconnect Last.fm')).toBeInTheDocument();
});
