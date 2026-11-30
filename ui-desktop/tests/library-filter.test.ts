import {expect,test} from 'vitest';
import {activeFilterTags,defaultFilters,hasCustomFilters,sortAlbums} from '../src/LibraryFilter';
import {albumLossless,albumQuality} from '../src/albumQuality';
import {compileListFind} from '../src/findQuery';
import type {Album} from '../src/types';

const albums:Album[]=[
 {id:'a',title:'Zebra',artist:'Beta',artist_id:'artist-beta',genre:'Pop',year:2018,duration:300,cover:null,track_ids:[1,2],release_type:'album'},
 {id:'b',title:'Alpha',artist:'Gamma',artist_id:'artist-gamma',genre:'Rock',year:2024,duration:400,cover:null,track_ids:[5,6],release_type:'album'},
 {id:'c',title:'Middle',artist:'Alpha',artist_id:'artist-alpha',genre:'Jazz',year:0,duration:200,cover:null,track_ids:[3,4],release_type:'album'},
];

test('sortAlbums supports recent, title, artist, and year ascending/descending with unknown years last',()=>{
 expect(sortAlbums(albums,'recent').map(a=>a.id)).toEqual(['b','c','a']);
 expect(sortAlbums(albums,'title').map(a=>a.id)).toEqual(['b','c','a']);
 expect(sortAlbums(albums,'artist').map(a=>a.id)).toEqual(['c','a','b']);
 expect(sortAlbums(albums,'year_desc').map(a=>a.id)).toEqual(['b','a','c']);
 expect(sortAlbums(albums,'year_asc').map(a=>a.id)).toEqual(['a','b','c']);
});

test('activeFilterTags and hasCustomFilters track active filters and clear individual tags',()=>{
 expect(activeFilterTags(defaultFilters)).toEqual([]);
 expect(hasCustomFilters(defaultFilters)).toBe(false);
 expect(hasCustomFilters({...defaultFilters,sort:'artist'})).toBe(true);
 const active={...defaultFilters,genre:'Pop',quality:'lossless' as const,favorites:true};
 const tags=activeFilterTags(active);
 expect(tags.map(t=>t.label)).toEqual(['Pop','Lossless','Favorites']);
 expect(tags[0].clear(active)).toEqual({...active,genre:''});
 expect(tags[1].clear(active)).toEqual({...active,quality:'all'});
 expect(tags[2].clear(active)).toEqual({...active,favorites:false});
});

test('album quality filters and Find predicates agree on known, mixed, and unknown audio',()=>{
 const flac={audio_quality:{format:'FLAC',lossless:true,sample_rate:null,bit_depth:null,bitrate:null,channels:null}};
 const mp3={audio_quality:{...flac.audio_quality,format:'MP3',lossless:false}};
 const cases=[
  {songs:[flac,flac],quality:'lossless'},
  {songs:[mp3,mp3],quality:'lossy'},
  {songs:[flac,mp3],quality:'mixed'},
  {songs:[mp3,{}],quality:'unknown'},
  {songs:[],quality:'unknown'},
 ];
 for(const {songs,quality} of cases){
  expect(albumQuality(songs)).toBe(quality);
  const record={lossless:albumLossless(songs)};
  expect(compileListFind('is:lossless')(record)).toBe(quality==='lossless');
  expect(compileListFind('is:lossy')(record)).toBe(quality==='lossy');
 }
});
