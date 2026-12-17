import {act,cleanup,render} from '@testing-library/react';
import {afterEach,beforeAll,describe,expect,it,vi} from 'vitest';
import ExpandedPlayer from '../src/ExpandedPlayer';
import type {Playback,Track} from '../src/types';

vi.mock('../src/LyricsView',()=>({
 default:()=>null,
 LiquidScene:()=>null,
}));
vi.mock('../src/AudioPanel',()=>({default:()=>null}));
vi.mock('../src/MotionArtwork',()=>({default:({children}:{children:React.ReactNode})=><>{children}</>}));
vi.mock('../src/depthArtwork',()=>({useDepthArtwork:()=>{}}));
vi.mock('../src/PlaybackProgress',()=>({default:()=>null}));

beforeAll(()=>{
 if(!HTMLDialogElement.prototype.showModal){
  HTMLDialogElement.prototype.showModal=function(){this.setAttribute('open','');};
 }
 if(!HTMLDialogElement.prototype.close){
  HTMLDialogElement.prototype.close=function(){this.removeAttribute('open');};
 }
});

afterEach(()=>{
 cleanup();
 vi.useRealTimers();
});

const trackOne={id:1,title:'Knock Yourself Out XD',artist:'Porter Robinson',album:'SMILE! :D',duration:170} as Track;
const trackTwo={id:2,title:'Cheerleader',artist:'Porter Robinson',album:'SMILE! :D',duration:236} as Track;

function playback(track:Track|null,entryId=10,position=0,isPlaying=true):Playback{
 return {
  track,
  is_playing:isPlaying,
  position,
  volume:1,
  shuffle:false,
  repeat:'off',
  queue:track?[track]:[],
  queue_index:track?0:null,
  queue_entry_ids:track?[entryId]:[],
 } as Playback;
}

function baseProps(overrides:Partial<React.ComponentProps<typeof ExpandedPlayer>>={}){
 return {
  open:true,
  view:'playing' as const,
  onView:()=>{},
  onClose:()=>{},
  player:playback(trackOne,10),
  cover:null,
  scale:1,
  theme:{},
  onAction:async()=>{},
  onFavorite:()=>{},
  items:[],
  origin:null,
  returnFocus:null,
  onPreviewPlay:async()=>{},
  onEditLyrics:()=>{},
  ...overrides,
 };
}

describe('ExpandedPlayer visualizer title and Now Playing toast',()=>{
 it('announces the first acknowledged track while Lyrics is open and removes the title when disabled',()=>{
  vi.useFakeTimers();
  const props=baseProps({visualizerMode:true,view:'lyrics',player:playback(null)});
  const {container,rerender}=render(<ExpandedPlayer {...props}/>);
  const current={...props,player:playback(trackOne,10)};
  rerender(<ExpandedPlayer {...current}/>);
  expect(container.querySelector('.expanded-player-dock .expanded-player-copy')).toHaveTextContent('Now playingKnock Yourself Out XD');
  expect(container.querySelector('.sr-only[role=status]')).toHaveTextContent('Now playing: Knock Yourself Out XD');
  rerender(<ExpandedPlayer {...current} visualizerSongName={false}/>);
  expect(container.querySelector('.expanded-player-copy')).toBeNull();
  expect(container.querySelector('.sr-only[role=status]')).toBeNull();
 });
 it('fades out the visualizer title after song start, ignores playback ticks, and re-shows on song change',()=>{
  vi.useFakeTimers();
  const {container,rerender,unmount}=render(<ExpandedPlayer {...baseProps({visualizerMode:true})}/>);
  const copy=()=>container.querySelector('.expanded-player-copy')!;

  expect(copy()).toHaveAttribute('data-visualizer-title','visible');
  expect(copy()).not.toHaveAttribute('aria-hidden');
  expect(container.querySelector('.song-change-notice')).toBeNull();

  act(()=>vi.advanceTimersByTime(3000));
  expect(copy()).toHaveAttribute('data-visualizer-title','hidden');
  expect(copy()).toHaveAttribute('aria-hidden','true');

  // Position ticks or pause/resume on the same song must not re-show the title.
  rerender(<ExpandedPlayer {...baseProps({visualizerMode:true,player:playback(trackOne,10,45,false)})}/>);
  expect(copy()).toHaveAttribute('data-visualizer-title','hidden');

  // Switching to a new song re-shows the title briefly and fades it out again.
  rerender(<ExpandedPlayer {...baseProps({visualizerMode:true,player:playback(trackTwo,11,0,true)})}/>);
  expect(copy()).toHaveAttribute('data-visualizer-title','visible');
  expect(copy()).not.toHaveAttribute('aria-hidden');
  expect(container.querySelector('.song-change-notice')).toBeNull();
  const firstAnnouncement=container.querySelector('.sr-only[role=status] span');
  expect(firstAnnouncement).toHaveTextContent('Now playing: Cheerleader — Porter Robinson');

  // Advancing to a duplicate queue entry before the previous notice clears replaces the live-region child node.
  act(()=>vi.advanceTimersByTime(1000));
  rerender(<ExpandedPlayer {...baseProps({visualizerMode:true,player:playback(trackTwo,12,0,true)})}/>);
  const secondAnnouncement=container.querySelector('.sr-only[role=status] span');
  expect(secondAnnouncement).toHaveTextContent('Now playing: Cheerleader — Porter Robinson');
  expect(secondAnnouncement).not.toBe(firstAnnouncement);

  act(()=>vi.advanceTimersByTime(3000));
  expect(copy()).toHaveAttribute('data-visualizer-title','hidden');

  // Playing another duplicate queue entry after fade-out also re-shows the title.
  rerender(<ExpandedPlayer {...baseProps({visualizerMode:true,player:playback(trackTwo,13,0,true)})}/>);
  expect(copy()).toHaveAttribute('data-visualizer-title','visible');

  unmount();
  expect(vi.getTimerCount()).toBe(0);
 });

 it('keeps the title visible and renders SongChangeNotice outside the visualizer',()=>{
  vi.useFakeTimers();
  const {container,rerender}=render(<ExpandedPlayer {...baseProps({visualizerMode:false})}/>);
  const copy=()=>container.querySelector('.expanded-player-copy')!;
  const notice=()=>container.querySelector('.song-change-notice');

  expect(copy()).not.toHaveAttribute('data-visualizer-title');
  expect(notice()).not.toBeNull();
  expect(notice()).not.toHaveAttribute('data-visible');

  act(()=>vi.advanceTimersByTime(5000));
  expect(copy()).not.toHaveAttribute('data-visualizer-title');

  rerender(<ExpandedPlayer {...baseProps({visualizerMode:false,player:playback(trackTwo,11,0,true)})}/>);
  expect(notice()).toHaveAttribute('data-visible','true');
  expect(notice()).toHaveTextContent('Now playing');
  expect(notice()).toHaveTextContent('Cheerleader');
 });
});
