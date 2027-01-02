import {cleanup,render,within} from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import {afterEach,expect,test,vi} from 'vitest';
import SuperCommand,{type SlashCommand} from '../src/SuperCommand';
import type {Album,Library,Track} from '../src/types';

const tracks:Track[]=Array.from({length:22},(_,i)=>({
 id:i+1,path:`opening-${i}.flac`,stable_id:`opening-${i}`,title:`Opening ${i+1}`,artist:'Moonspindle',album:'Teacup Parade',
 genre:'Pop',year:2020,track_number:i+1,disc_number:1,duration:180,favorited:false,available:true,cover_art_path:null,
 audio_quality:{format:i===0?'MP3':'FLAC',lossless:i!==0,sample_rate:null,bit_depth:null,bitrate:null,channels:null},
}));
const album:Album={id:'parade',title:'Teacup Parade',artist:'Moonspindle',artist_id:'moonspindle',genre:'Pop',year:2020,cover:null,track_ids:[1,2],duration:360};
const unavailable:Track={...tracks[0],id:23,title:'Missing Teacups',available:false};
const library:Library={tracks:[...tracks,unavailable],albums:[album],artists:[],genres:[],sources:[]};

function renderSearch(searchLibrary=library,slashCommands:SlashCommand[]=[]){
 const onPlay=vi.fn(),onAlbum=vi.fn();
 const view=within(render(<SuperCommand presentation="page" open library={searchLibrary} collections={[]} recommendations={[]} isPlaying={false} hasTrack={false} slashCommands={slashCommands}
  onClose={vi.fn()} onPlay={onPlay} onAlbum={onAlbum} onArtist={vi.fn()} onCollection={vi.fn()} onNavigate={vi.fn()} onPlayback={vi.fn()} onQueue={vi.fn()} onCreate={vi.fn()}/>).container);
 return {view,field:view.getByRole('combobox'),user:userEvent.setup(),onPlay,onAlbum};
}

afterEach(cleanup);

test('slash mode lists commands and aliases, supports arrows, and never runs an unavailable command',async()=>{
 const add=vi.fn(),artist=vi.fn(),album=vi.fn();
 const {view,field,user}=renderSearch(library,[
  {name:'addtolastplaylist',aliases:['addtolp'],description:'Add to the last playlist',icon:'Playlist',unavailable:'Add a song to a playlist first.',run:add},
  {name:'gotoartist',description:'Open the playing artist',icon:'Artist',run:artist},
  {name:'gotoalbum',description:'Open the playing album',icon:'Album',run:album},
 ]);
 await user.type(field,'/');
 expect(view.getAllByRole('option')).toHaveLength(3);
 expect(view.queryByRole('tablist')).not.toBeInTheDocument();
 const unavailable=view.getByRole('option',{name:/\/addtolastplaylist.*\/addtolp.*Add a song to a playlist first/});
 expect(unavailable).toHaveAttribute('aria-disabled','true');
 await user.click(unavailable);
 expect(field).toHaveFocus();
 await user.keyboard('{Enter}');
 expect(add).not.toHaveBeenCalled();
 await user.keyboard('{ArrowDown}{Enter}');
 expect(artist).toHaveBeenCalledOnce();
 artist.mockClear();
 await user.type(field,'goto');
 await user.keyboard('{ArrowDown}{Enter}');
 expect(album).toHaveBeenCalledOnce();
 expect(artist).not.toHaveBeenCalled();
 await user.clear(field);
 await user.type(field,'/AddToLP');
 expect(view.getAllByRole('option')).toHaveLength(1);
 expect(view.getByRole('option')).toHaveAccessibleName(/\/addtolastplaylist.*\/addtolp/);
 await user.clear(field);
 await user.type(field,'/artist');
 expect(view.queryByRole('option')).not.toBeInTheDocument();
 expect(view.getByText(/No commands match/)).toBeInTheDocument();
});

test('Enter activates the focused scope or Clear search without opening a result',async()=>{
 const {view,field,user,onPlay,onAlbum}=renderSearch();
 await user.type(field,'Moonspindle');
 const scope=view.getByRole('tab',{name:/^Albums/});
 scope.focus();
 await user.keyboard('{Enter}');
 expect(scope).toHaveAttribute('aria-selected','true');
 expect(field).toHaveFocus();
 const clear=view.getByRole('button',{name:'Clear search'});
 clear.focus();
 await user.keyboard('{Enter}');
 expect(field).toHaveValue('');
 expect(field).toHaveFocus();
 expect(onPlay).not.toHaveBeenCalled();
 expect(onAlbum).not.toHaveBeenCalled();
});

test('keyboard navigation scrolls the selected result instead of the selected scope',async()=>{
 const {view,field,user}=renderSearch();
 await user.type(field,'Moonspindle');
 const scroll=vi.mocked(HTMLElement.prototype.scrollIntoView);
 scroll.mockClear();
 await user.keyboard('{ArrowDown}');
 const result=view.getByRole('option',{selected:true});
 expect(field).toHaveAttribute('aria-activedescendant',result.id);
 expect(scroll.mock.contexts.at(-1)).toBe(result);
});

test('one truncated category can expand from its preview',async()=>{
 const {view,field,user}=renderSearch();
 await user.type(field,'title:Opening');
 expect(view.getAllByRole('option')).toHaveLength(12);
 await user.click(view.getByRole('tab',{name:/^Songs\s*22$/}));
 expect(view.getAllByRole('option')).toHaveLength(22);
 await user.click(view.getByRole('tab',{name:'All'}));
 expect(view.getAllByRole('option')).toHaveLength(12);
});

test('a large scope can show matches beyond forty in keyboard-accessible batches',async()=>{
 const extra=Array.from({length:63},(_,i)=>({...tracks[0],id:i+24,title:`Opening Extra ${i+1}`}));
 const {view,field,user,onPlay}=renderSearch({...library,tracks:[...library.tracks,...extra]});
 await user.type(field,'title:Opening');
 await user.click(view.getByRole('tab',{name:/^Songs\s*85$/}));
 expect(view.getAllByRole('option')).toHaveLength(40);
 expect(view.getByText('Showing 40 of 85 results')).toBeInTheDocument();

 const more=view.getByRole('button',{name:'Show more results'});
 for(const control of [
  view.getByRole('button',{name:'Clear search'}),
  view.getByRole('button',{name:'Close SuperCommand'}),
  view.getByRole('tab',{name:'All'}),
  view.getByRole('tab',{name:/^Songs\s*85$/}),
  more,
 ]){
  await user.tab();
  expect(control).toHaveFocus();
 }
 await user.keyboard('{Enter}');
 expect(field).toHaveFocus();
 const options=view.getAllByRole('option');
 expect(options).toHaveLength(80);
 expect(field).toHaveAttribute('aria-activedescendant',options[40].id);
 expect(onPlay).not.toHaveBeenCalled();

 await user.click(more);
 expect(view.getAllByRole('option')).toHaveLength(85);
 expect(more).not.toBeInTheDocument();
 await user.type(field,' -live');
 expect(view.getAllByRole('option')).toHaveLength(40);
});

test.each(['is:lossy','is:lossless'])('%s excludes mixed albums but matches known songs',async(query)=>{
 const {view,field,user}=renderSearch();
 await user.type(field,query);
 expect(view.queryByRole('group',{name:'Albums'})).not.toBeInTheDocument();
 expect(view.getAllByRole('option').length).toBeGreaterThan(0);
});

test('an explicit availability search shows unavailable songs without offering playback',async()=>{
 const {view,field,user,onPlay}=renderSearch();
 await user.type(field,'Missing Teacups');
 expect(view.queryByRole('option',{name:/Missing Teacups/})).not.toBeInTheDocument();
 await user.clear(field);
 await user.type(field,'is:unavailable');
 const song=view.getByRole('option',{name:/Missing Teacups.*Unavailable/});
 expect(song).toHaveAttribute('aria-disabled','true');
 await user.keyboard('{Enter}');
 await user.click(song);
 expect(onPlay).not.toHaveBeenCalled();
});

test('titled commands run from ordinary search, take a value and return as recents',async()=>{
 localStorage.removeItem('musicos-recent-commands');
 const plain=vi.fn(),level=vi.fn();
 const {view,field,user}=renderSearch(library,[{name:'volume',title:'Set volume…',description:'Loudness',icon:'Audio',run:plain,argument:text=>/^\d+$/.test(text)?{title:`Set volume to ${text}%`,run:()=>level(Number(text))}:null}]);
 await user.type(field,'volume 40');
 expect(view.getAllByRole('option')[0]).toHaveAccessibleName(/Set volume to 40%/);
 await user.keyboard('{Enter}');
 expect(level).toHaveBeenCalledWith(40);expect(plain).not.toHaveBeenCalled();
 await user.clear(field);
 expect(within(view.getByRole('group',{name:'Recent'})).getByRole('option')).toHaveAccessibleName(/Set volume/);
});
