import type {Track} from './types';

export function albumQuality(songs:readonly Pick<Track,'audio_quality'>[]){
 if(!songs.length||songs.some(t=>!t.audio_quality))return 'unknown';
 if(songs.every(t=>t.audio_quality?.lossless))return 'lossless';
 if(songs.every(t=>!t.audio_quality?.lossless))return 'lossy';
 return 'mixed';
}

export function albumLossless(songs:readonly Pick<Track,'audio_quality'>[]){
 const quality=albumQuality(songs);
 return quality==='lossless'?true:quality==='lossy'?false:undefined;
}
