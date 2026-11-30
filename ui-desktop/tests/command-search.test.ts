import {expect,test} from 'vitest';
import {searchScore,groupMusicResults,highlightParts,rankMusicResults} from '../src/commandSearch';
test('exact release matches precede songs matched through their album or credits',()=>{
 const items=[{group:'Songs',title:'TEACUP EYES',score:searchScore('kazootopia','TEACUP EYES')},{group:'Albums',title:'KAZOOTOPIA',score:searchScore('kazootopia','KAZOOTOPIA')}];
 expect(groupMusicResults(items).map(item=>item.title)).toEqual(['KAZOOTOPIA','TEACUP EYES']);
 expect(searchScore('pink','PinkPuddleworks')).toBeLessThan(searchScore('pink','The Pink Album'));
});
test('groups prioritize their best match, retain stable ties and bound large libraries',()=>{
 const rows=Array.from({length:200},(_,i)=>({group:'Songs',title:`Song ${i}`,score:2}));
 expect(groupMusicResults(rows)).toHaveLength(12);
 expect(rankMusicResults(rows)).toHaveLength(200);
 expect(groupMusicResults([{group:'Albums',title:'Album',score:3},{group:'Artists',title:'Exact',score:0}])[0].group).toBe('Artists');
 expect(groupMusicResults([{group:'Genres',title:'Dream Pop',score:0}])[0].group).toBe('Genres');
});
test('searchScore normalizes diacritics and ranks fuzzy matches ahead of misses',()=>{
 expect(searchScore('deja','Déjà Teacup')).toBe(1);
 expect(searchScore('draming','Dreaming')).toBe(4);
 expect(searchScore('zzzz','Dreaming')).toBe(5);
});
test('highlightParts splits matched terms case-insensitively without mutating text',()=>{
 expect(highlightParts('Clockwork Confetti',['confetti'])).toEqual([
  {text:'Clockwork ',match:false},
  {text:'Confetti',match:true},
 ]);
 expect(highlightParts('Plain Title',[])).toEqual([{text:'Plain Title',match:false}]);
});
test('accent-insensitive highlights preserve the original characters and combining marks',()=>{
 expect(highlightParts('☕ Déjà Cafe\u0301',['deja','café'])).toEqual([
  {text:'☕ ',match:false},
  {text:'Déjà',match:true},
  {text:' ',match:false},
  {text:'Cafe\u0301',match:true},
 ]);
});
