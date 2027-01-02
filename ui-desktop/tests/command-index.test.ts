import {expect,test} from 'vitest';
import {searchLibrary} from '../src/commandIndex';
import {commandScore} from '../src/commandSearch';
import type {Library,Track} from '../src/types';
const track=(id:number,title:string,extra:Partial<Track>={}):Track=>({id,path:`${id}.flac`,stable_id:`${id}`,title,artist:'Velvet Static',album:'Lagoon',genre:'Pop',year:2020,track_number:id,disc_number:1,duration:100,favorited:false,available:true,cover_art_path:null,...extra});
const make=(tracks:Track[]):Library=>({tracks,albums:[{id:'a',title:'Lagoon',artist:'Velvet Static',artist_id:'v',genre:'Pop',year:2020,cover:null,track_ids:tracks.map(t=>t.id),duration:1}],artists:[],genres:[],sources:[]});
test('matches come back best first, then by title',()=>{
 const library=make([track(1,'Zebra Moon'),track(2,'Moonlight'),track(3,'Moon'),track(4,'A Moon')]);
 expect(searchLibrary('moon',library,[],true).map(match=>match.title)).toEqual(['Moon','Moonlight','A Moon','Zebra Moon']);
});
test('the prepared index follows changed songs and live album filters',()=>{
 const song=track(1,'Opening'),library=make([song]);
 expect(searchLibrary('is:favorite',library,[],true)).toHaveLength(0);
 const next={...make([{...song,title:'Closing',favorited:true}]),albums:library.albums};
 expect(searchLibrary('is:favorite',next,[],true).map(match=>match.group)).toEqual(['Songs','Albums']);
 expect(searchLibrary('opening',next,[],true)).toHaveLength(0);
 expect(searchLibrary('closing',next,[],true)).toHaveLength(1);
});
test('commands match by word, initials, keyword and small typos, and nothing else',()=>{
 expect(commandScore('go to','Go to Albums')).toBe(1);
 expect(commandScore('albums go','Go to Albums')).toBe(2);
 expect(commandScore('gta','Go to Albums')).toBe(3);
 expect(commandScore('eq','Audio settings',['eq'])).toBe(0);
 expect(commandScore('visualiser','Open visualizer')).toBe(4);
 expect(commandScore('moonlight','Open visualizer')).toBeNull();
});
