export type ExtensionIcon=string|{name:string;color:string};
export type ExtensionPermission='playback'|'playback-control'|'library'|'lyrics'|'song-edits';
export type SongEdit={start:number;end:number;/** Without a stem, the part is skipped. */stem?:string};
export type SongMods={enabled:boolean;edits:SongEdit[]};
export type SongModsRequest={action:'list'}|{action:'get'|'stems'|'beats';track_id:number}|{action:'set';track_id:number;mods:SongMods};
export type ExtensionManifest={
 id:string;name:string;version:string;author:string;description:string;icon:ExtensionIcon;main:string;
 permissions:ExtensionPermission[];hosts:string[];panel:boolean|{width?:number;height?:number};
 translator:boolean;background:boolean;theme:'app'|'none';
};
export type Extension=ExtensionManifest&{enabled:boolean;local:boolean;icon_image:string|null;needs_compile:boolean;revision:string};
export type MarketplaceListing=ExtensionManifest&{icon_image?:string|null};
export type ExtensionRequest={action:string;id?:string;version?:string;path?:string;enabled?:boolean;code?:string;values?:Record<string,unknown>};
export type ExtensionResponse={extensions?:Extension[];marketplace?:MarketplaceListing[];source?:string;values?:Record<string,unknown>};
export const permissionText:Record<ExtensionPermission,string>={
 playback:'See what’s playing',
 'playback-control':'Control playback and the queue',
 library:'See the songs in your library',
 lyrics:'Read the playing song’s lyrics',
 'song-edits':'Mute and skip parts of songs while they play. Your music files stay unchanged',
};
/** Everything an extension can do, in the words shown before installing it. */
export function permissionList(item:Pick<ExtensionManifest,'permissions'|'hosts'|'translator'>){
 return [
  ...item.permissions.map(value=>permissionText[value]??value),
  ...(item.translator?['Receive lyrics to translate, when you choose it as your translator']:[]),
  ...item.hosts.map(host=>`Connect to ${host}`),
 ];
}
export function newerVersion(a:string,b:string){
 const left=a.split('.').map(Number),right=b.split('.').map(Number);
 for(let i=0;i<3;i++)if(left[i]!==right[i])return left[i]>right[i];
 return false;
}
