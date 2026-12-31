import {describe,it,expect} from 'vitest';
import {activeLyricIndices,lossyLrc,lyricIndex,lyricPauses,lyricPauseAt,changeLyricLine,editLyricText,lyricText,visibleLyricLine,parseStamp,formatStamp,type LyricDocument} from '../src/lyrics';
import {shouldCommitSwipe,acceptsBackAxis} from '../src/useBackSwipe';
import {clockPosition,type Clock} from '../src/playbackFeed';
const doc:LyricDocument={version:'1.0',metadata:{title:'',artist:'',album:'',offset_ms:200,instrumental:false},plain:'',lines:[{text:'a',start_ms:1000},{text:'b',start_ms:2000},{text:'c',start_ms:2000}]};
describe('lyric clock and editing',()=>{it('uses offsets and the last repeated timestamp',()=>{expect(lyricIndex(doc,1.1)).toBe(-1);expect(lyricIndex(doc,1.2)).toBe(0);expect(lyricIndex(doc,2.2)).toBe(2);});it('preserves words until the timed text changes',()=>{const line={text:'a',start_ms:10,words:[{text:'a',start_ms:10}]};expect(changeLyricLine(line,'a')).toBe(line);expect(changeLyricLine(line,'b').words).toEqual([]);});it('validates manual timing',()=>{expect(parseStamp('1:02.345')).toBe(62345);expect(formatStamp(62345)).toBe('1:02.345');expect(parseStamp('1:99')).toBeNull();});it('interpolates only acknowledged playing time within the telemetry horizon',()=>{const clock:Clock={trackId:1,receivedAt:1000,playing:true,speed:1.5,position:10,levels:[],reverbFrames:0};expect(clockPosition(clock,1200)).toBeCloseTo(10.3);expect(clockPosition(clock,3000)).toBe(10.75);expect(clockPosition({...clock,playing:false},1200)).toBe(10);});});
describe('direct back gesture',()=>{it('commits only enough distance or a deliberate flick',()=>{expect(shouldCommitSwipe(249,1000,.1)).toBe(false);expect(shouldCommitSwipe(250,1000,.1)).toBe(true);expect(shouldCommitSwipe(59,1000,2)).toBe(false);expect(shouldCommitSwipe(60,1000,.6)).toBe(true);expect(acceptsBackAxis(-12,2)).toBe(true);expect(acceptsBackAxis(-12,20)).toBe(false);});});

it('word editing reconciles visible lines and preserves unchanged word timings through insertion and deletion',()=>{const a={text:'one',start_ms:1000,words:[{text:'one',start_ms:1000}]},b={text:'two',start_ms:2000,words:[{text:'two',start_ms:2000}]};const source={...doc,plain:'one\ntwo',lines:[a,b]};const changed=editLyricText(source,'ONE\ntwo');expect(changed.lines[0].words).toEqual([]);expect(changed.lines[1]).toBe(b);expect(lyricText(changed)).toBe('ONE\ntwo');const inserted=editLyricText(source,'one\nnew\ntwo');expect(inserted.lines[0]).toBe(a);expect(inserted.lines[2]).toBe(b);expect(inserted.lines[1]).toEqual({text:'new',start_ms:1000});expect(editLyricText(inserted,'one\ntwo').lines).toEqual([a,b]);expect(source.lines).toEqual([a,b]);});
it('duplicate empty cues do not add giant gaps; a real instrumental break remains visible',()=>{const source={...doc,lines:[{text:'one',start_ms:1000},{text:'',start_ms:2000},{text:'two',start_ms:2000},{text:'',start_ms:5000},{text:'three',start_ms:10000}]};expect(visibleLyricLine(source,1)).toBe(false);expect(visibleLyricLine(source,3)).toBe(true);expect(lyricIndex({...source,metadata:{...source.metadata,offset_ms:0},lines:[{text:'one',start_ms:1000},{text:'',start_ms:1000}]},1.5)).toBe(0);});

it('overlapping voices share the acknowledged clock and explicit ends survive later cues',()=>{const duet={...doc,metadata:{...doc.metadata,offset_ms:0,duration_ms:10000},lines:[{text:'lead',start_ms:1000,end_ms:6000},{text:'reply',start_ms:2000,end_ms:4000},{text:'together',start_ms:6000,end_ms:8000}]};expect(activeLyricIndices(duet,2.5)).toEqual([0,1]);expect(activeLyricIndices(duet,4)).toEqual([0]);expect(activeLyricIndices(duet,6)).toEqual([2]);expect(activeLyricIndices(duet,8)).toEqual([]);expect(lossyLrc(duet)).toBe(true);});
it('equal timestamps remain active together when line ends are absent',()=>{expect(activeLyricIndices(doc,2.2)).toEqual([1,2]);});
it('keeps a genuinely timed voice active until its final word ends, across a second voice',()=>{
 const duet:LyricDocument={...doc,metadata:{...doc.metadata,offset_ms:0},lines:[{text:'Hold',start_ms:1000,words:[{text:'Hold',start_ms:1000,end_ms:4000}]},{text:'Second',start_ms:2000,end_ms:3000}]};expect(activeLyricIndices(duet,2.5)).toEqual([0,1]);expect(activeLyricIndices(duet,3.5)).toEqual([0]);expect(activeLyricIndices(duet,4)).toEqual([]);
});
it('keeps a sequential word-timed line current through the rest before the next cue',()=>{
 const timed:LyricDocument={...doc,metadata:{...doc.metadata,offset_ms:0},lines:[{text:'Hold on',start_ms:0,words:[{text:'Hold',start_ms:0,end_ms:400},{text:'on',start_ms:400,end_ms:900}]},{text:'Later',start_ms:2500,words:[{text:'Later',start_ms:2500,end_ms:3200}]}]};
 expect(activeLyricIndices(timed,.95)).toEqual([0]);expect(activeLyricIndices(timed,2.4)).toEqual([0]);expect(activeLyricIndices(timed,2.5)).toEqual([1]);
});

it('keeps duets active until both voices finish, then marks long rests on the source clock',()=>{
 const duet={...doc,lines:[
  {text:'Lead',start_ms:1000,end_ms:8000},
  {text:'Reply',start_ms:2000,end_ms:4000},
  {text:'Return',start_ms:16000,words:[{text:'Return',start_ms:16000,end_ms:17500}]},
  {text:'♪',start_ms:19000},
  {text:'Final',start_ms:26000,end_ms:28000},
 ]};
 const rests=lyricPauses(duet,37);
 expect(rests).toEqual([{before:2,start:8200,end:16200},{before:5,start:28200,end:37000}]);
 expect(lyricPauseAt(rests,6)).toBeUndefined();
 expect(lyricPauseAt(rests,10)).toBe(rests[0]);
 expect(lyricPauseAt(rests,16.2)).toBeUndefined();
});

it('estimates a pause only when line-only cues are far apart',()=>{
 const simple={...doc,lines:[{text:'First line',start_ms:0},{text:'Second',start_ms:5000},{text:'Back',start_ms:23000}]};
 expect(lyricPauses(simple,27)).toEqual([{before:2,start:9200,end:23200}]);
});
