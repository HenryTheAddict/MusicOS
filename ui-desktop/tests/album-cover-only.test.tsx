import {cleanup,render,screen,waitFor} from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import {afterEach,expect,test,vi} from 'vitest';
import type {Album,AlbumReview} from '../src/types';

const mocks=vi.hoisted(()=>({call:vi.fn()}));
vi.mock('../src/bridge',()=>({artwork:(path:string|null|undefined)=>path??'',call:mocks.call,errorText:String,native:false}));
vi.mock('../src/components',()=>({Cover:({title}:{title:string})=><span aria-hidden="true">{title}</span>,Icon:()=>null}));
import AlbumMetadata from '../src/AlbumMetadata';
import {invalidateDisplay} from '../src/displayData';

const album={id:'record',title:'Record',artist:'Artist',cover:'old.png',track_ids:[1,2]} as Album;
const comparison:AlbumReview={
 album_id:album.id,title:album.title,artist:album.artist,token:'version-1',cover:'old.png',
 rows:[1,2].map(track_id=>({track_id,current:{title:`Song ${track_id}`,album:'Record',artist:'Artist',year:2000,revision:1},
  candidate:{album:'Different edition',year:2020,artwork_path:`cover-${track_id}.png`},candidate_token:`candidate-${track_id}`})),
};
afterEach(()=>{cleanup();invalidateDisplay();mocks.call.mockReset();});
test('saving a cover requires a proposal and submits artwork only even with checked tags',async()=>{
 mocks.call.mockImplementation(async (_command,args)=>args.request?.action==='detail'?{album:comparison}:{count:2});
 const props={album,lyrics:false,epoch:0,playing:false,onTab:()=>{},onSong:()=>{},onLyrics:()=>{},
  onDirty:()=>{},onSaving:()=>{},onSaved:()=>{},onRefresh:async()=>{}};
 const user=userEvent.setup();
 const view=render(<AlbumMetadata {...props} tab="details"/>);
 const choice=await screen.findByRole('checkbox',{name:'Apply album to 2 songs'});
 expect(choice).not.toBeChecked();
 await user.click(choice);
 view.rerender(<AlbumMetadata {...props} tab="cover"/>);
 expect(screen.getByRole('button',{name:'Save cover'})).toBeDisabled();
 await user.click(screen.getByRole('radio',{name:/Cover 2/}));
 await user.click(screen.getByRole('button',{name:'Save cover'}));
 await waitFor(()=>expect(mocks.call).toHaveBeenCalledWith('album_metadata',{request:{
  action:'apply',album_id:'record',token:'version-1',rows:[{track_id:2,fields:['artwork']}],write_files:false,
 }}));
 expect(screen.getByRole('heading',{name:'Record'})).toBeVisible();
});

test('new comparison invalidates confirmation and preserves a manual draft for a new review',async()=>{
 let current=comparison;
 mocks.call.mockImplementation(async (_command,args)=>args.request?.action==='detail'?{album:current}:2);
 const props={album,lyrics:false,playing:false,onTab:()=>{},onSong:()=>{},onLyrics:()=>{},
  onDirty:()=>{},onSaving:()=>{},onSaved:()=>{},onRefresh:async()=>{}};
 const user=userEvent.setup();
 const view=render(<AlbumMetadata {...props} tab="details" epoch={0}/>);
 const year=await screen.findByRole('textbox',{name:'Year'});
 await user.clear(year);
 await user.type(year,'2023');
 await user.click(screen.getByRole('button',{name:'Save to files too…'}));
 expect(screen.getByRole('button',{name:'Save and write file tags'})).toBeDisabled();
 current={...comparison,token:'version-2',rows:comparison.rows.map(row=>({...row,current:{...row.current,revision:2,year:2022}}))};
 view.rerender(<AlbumMetadata {...props} tab="details" epoch={1}/>);
 await screen.findByText(/This album changed/);
 expect(screen.queryByRole('button',{name:'Save and write file tags'})).toBeNull();
 expect(screen.getByRole('textbox',{name:'Year'})).toHaveValue('2023');
 await user.click(screen.getByRole('button',{name:'Save changes'}));
 await waitFor(()=>expect(mocks.call).toHaveBeenCalledWith('metadata_edit',{
  ids:[1,2],patch:{year:2023},revisions:[[1,2],[2,2]],writeFiles:false,
 }));
});

test('mixed album values identify their songs and stay out of unrelated edits',async()=>{
 const mixed={...comparison,rows:comparison.rows.map(row=>({...row,current:{...row.current,album_artist:row.track_id===1?'First artist':'Second artist'}}))};
 mocks.call.mockImplementation(async (_command,args)=>args.request?.action==='detail'?{album:mixed}:2);
 const user=userEvent.setup();
 render(<AlbumMetadata album={album} lyrics={false} playing={false} tab="details" epoch={0}
  onTab={()=>{}} onSong={()=>{}} onLyrics={()=>{}} onDirty={()=>{}} onSaving={()=>{}} onSaved={()=>{}} onRefresh={async()=>{}}/>);
 expect(await screen.findByRole('textbox',{name:'Album artist'})).toHaveAttribute('placeholder','Mixed values');
 await user.click(screen.getByText('See affected songs',{exact:true}));
 expect(screen.getByText('First artist',{exact:true})).toBeVisible();
 expect(screen.getByText('Second artist',{exact:true})).toBeVisible();
 await user.type(screen.getByRole('textbox',{name:'Genre'}),'Electronic');
 await user.keyboard('{Enter}');
 await waitFor(()=>expect(mocks.call).toHaveBeenCalledWith('metadata_edit',{
  ids:[1,2],patch:{genre:'Electronic'},revisions:[[1,1],[2,1]],writeFiles:false,
 }));
});

test('lower-resolution cover remains a deliberate cover-only review',async()=>{
 const match={...comparison,resolution:[1200,1200],rows:comparison.rows.map(row=>({...row,art_resolution:[600,542]}))};
 mocks.call.mockResolvedValue({album:match});
 const user=userEvent.setup();
 render(<AlbumMetadata album={album} lyrics={false} playing={false} tab="cover" epoch={0}
  onTab={()=>{}} onSong={()=>{}} onLyrics={()=>{}} onDirty={()=>{}} onSaving={()=>{}} onSaved={()=>{}} onRefresh={async()=>{}}/>);
 await user.click(await screen.findByRole('radio',{name:/Cover 1/}));
 expect(screen.getByText('Lower resolution')).toBeVisible();
 await user.click(screen.getByRole('button',{name:'Review lower-resolution cover'}));
 expect(screen.getByRole('heading',{name:'Review cover update'})).toBeVisible();
 expect(screen.getByText(/This replaces the cover for 2 songs on Record/)).toBeVisible();
 expect(mocks.call.mock.calls.every(([,args])=>args.request.action==='detail')).toBe(true);
});

test('song titles and numbers save together from the list, one change per edited song',async()=>{
 mocks.call.mockImplementation(async (_command,args)=>args.request?.action==='detail'?{album:comparison}:1);
 const saved=vi.fn(),user=userEvent.setup();
 render(<AlbumMetadata album={album} lyrics={false} playing={false} tab="songs" epoch={0}
  onTab={()=>{}} onSong={()=>{}} onLyrics={()=>{}} onDirty={()=>{}} onSaving={()=>{}} onSaved={saved} onRefresh={async()=>{}}/>);
 const title=await screen.findByRole('textbox',{name:'Title for Song 1'});
 expect(screen.getByRole('button',{name:'Save songs'})).toBeDisabled();
 await user.clear(title);await user.type(title,'Opening');
 await user.type(screen.getByRole('textbox',{name:'Track number for Song 1'}),'4');
 await user.type(screen.getByRole('textbox',{name:'Track number for Song 2'}),'5{Enter}');
 await waitFor(()=>expect(saved).toHaveBeenCalledWith('Saved details for 2 songs.',2));
 expect(mocks.call).toHaveBeenCalledWith('metadata_edit',{ids:[1],patch:{title:'Opening',track_number:4},revisions:[[1,1]],writeFiles:false});
 expect(mocks.call).toHaveBeenCalledWith('metadata_edit',{ids:[2],patch:{track_number:5},revisions:[[2,1]],writeFiles:false});
});
test('bulk editing sends only typed fields and can clear mixed values',async()=>{
 const {default:BatchMetadata}=await import('../src/BatchMetadata');
 mocks.call.mockImplementation(async (command)=>command==='metadata_files'?{values:[{id:1,revision:3},{id:2,revision:4}]}:2);
 const tracks=[1,2].map(id=>({id,title:`Song ${id}`,artist:'Artist',album:'Record',album_artist:'',genre:id===1?'Pop':'Rock',year:2000,track_number:id,disc_number:1})) as unknown as import('../src/types').Track[];
 const user=userEvent.setup(),saved=vi.fn();
 render(<BatchMetadata tracks={tracks} initialIds={[1,2]} onRefresh={async()=>{}} onSaved={saved}/>);
 expect(screen.queryByRole('textbox',{name:'Title'})).toBeNull();
 await user.type(screen.getByRole('textbox',{name:'Album artist'}),'Everyone');
 await user.click(screen.getByRole('button',{name:'Clear genre'}));
 await user.click(screen.getByRole('button',{name:'Save 2 songs'}));
 await waitFor(()=>expect(saved).toHaveBeenCalledWith('Saved details for 2 songs.',1));
 expect(mocks.call).toHaveBeenCalledWith('metadata_edit',{ids:[1,2],patch:{album_artist:'Everyone',genre:''},writeFiles:false,revisions:[[1,3],[2,4]]});
});
