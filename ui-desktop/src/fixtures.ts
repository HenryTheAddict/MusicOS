// Development-only fixtures. Production builds remove this module's import branch.
import { defaultPreferences, emptyPlayback, emptyTask } from "./bridge";
import type {
  Album,
  Artist,
  Library,
  Playback,
  Preferences,
  Track,
  ICloudStatus,
} from "./types";
const fixtureAssets = Object.fromEntries(
  Object.entries(
    import.meta.glob("../../assets/{covers,artists}/*.png", {
      eager: true,
      query: "?url",
      import: "default",
    }),
  ).map(([p, u]) => [p.replace("../../", ""), u as string]),
);
const seeds = [
  ["Bubblewrap Lagoon", "Velvet Static", "bubblewrap-lagoon"],
  ["Cardboard Carnivals", "Velvet Static", "cardboard-carnivals"],
  ["Mechanical Marshmallows", "Pixel Ferrets", "mechanical-marshmallows"],
  ["Clockwork Confetti", "Pixel Ferrets", "clockwork-confetti"],
  ["Teapot Tornadoes", "Tangerine Teacups", "teapot-tornadoes"],
  ["The Sleepy Kazoo", "Tangerine Teacups", "sleepy-kazoo"],
  ["Hush, We’re Dreaming in Teacups", "Moonspindle", "dreaming-teacups"],
  ["Marshmallow Observatory", "Moonspindle", "marshmallow-observatory"],
  ["Teacup Parade", "Moonspindle", "teacup-parade"],
  ["Sock Rocket", "Blanket Comets", "sock-rocket"],
  ["Umbrella Acrobatics", "Pocket Kites", "umbrella-acrobatics"],
  ["Marmalade Meteorites", "Marmalade Robots", "marmalade-meteorites"],
];
const tracks: Track[] = [];
const albums: Album[] = [];
const artists: Artist[] = [];
for (let a = 0; a < seeds.length; a++) {
  const [title, name, cover] = seeds[a];
  let artist = artists.find((artist) => artist.name === name);
  if (!artist) {
    artist = {
      id: `local/artist/${artists.length}`,
      name,
      portrait: name === "Moonspindle" ? fixtureAssets["assets/artists/moonspindle.png"] : null,
      album_ids: [],
      track_ids: [],
    };
    artists.push(artist);
  }
  const album: Album = {
    id: `local/album/${a}`,
    artist_id: artist.id,
    title,
    artist: name,
    cover: fixtureAssets[`assets/covers/${cover}.png`],
    genre: ["Electronic", "Alternative", "Rock"][a % 3],
    year: 2011,
    track_ids: [],
    duration: 0,
  };
  artist.album_ids.push(album.id);
  for (let n = 0; n < 12; n++) {
    const id = tracks.length + 1;
    const song =
      a === 6
        ? [
            "Prelude for a Paper Kite",
            "The Clockwork Jellyfish Waltz",
            "Reunion of the Sock Puppets",
            "Where the Teacups Float",
            "Wait for the Balloon Parade",
            "A Story for the Moonspindle",
          ][n % 6]
        : [
            "Opening",
            "Kazoo Sunrise",
            "A Long Way Home Through the City at Night",
            "Interlude",
            "Afterglow",
            "Closing",
          ][n % 6];
    tracks.push({
      id,
      path: `/fixture/${id}.flac`,
      title: song,
      artist: name,
      album: title,
      track_number: n + 1,
      disc_number: 1,
      duration: 157 + n * 13,
      genre: album.genre,
      year: album.year,
      stable_id: `fixture-${id}`,
      favorited: n === 1,
      available: true,
      audio_quality:{format:"FLAC",lossless:true,sample_rate:44100,bit_depth:16,bitrate:900,channels:2},
      cover_art_path: album.cover,
    });
    album.track_ids.push(id);
    artist.track_ids.push(id);
    album.duration += 157 + n * 13;
  }
  albums.push(album);
}
if (new URLSearchParams(location.search).has("largeAlbums")) {
  for (let index = albums.length; index < 1000; index++) {
    const source = albums[index % seeds.length];
    const track = { ...tracks.find(t => t.id === source.track_ids[0])!, id: tracks.length + 1, stable_id: `fixture-grid-${index}` };
    const album = { ...source, id: `local/album/${index}`, title: `Album ${String(index).padStart(4, "0")} with a long title`, track_ids: [track.id], duration: track.duration };
    track.album = album.title;
    tracks.push(track);
    albums.push(album);
    const artist = artists.find(a => a.id === album.artist_id)!;
    artist.album_ids.push(album.id);
    artist.track_ids.push(track.id);
  }
}
if (new URLSearchParams(location.search).has("large"))
  for (let i = tracks.length; i < 10000; i++)
    tracks.push({
      ...tracks[i % 144],
      id: i + 1,
      stable_id: `fixture-${i + 1}`,
      title: `Library song ${i + 1}`,
    });
if (new URLSearchParams(location.search).has('contributors')) {
 const album=albums.find(a=>a.title==='Teacup Parade')!;
 for(let i=0;i<17;i++)artists.push({id:`local/artist/guest-${i}`,name:i===0?'A contributor with a particularly long name':`Guest artist ${i+1}`,portrait:i%2?fixtureAssets['assets/artists/moonspindle.png']:null,album_ids:[album.id],track_ids:[album.track_ids[i%album.track_ids.length]]});
}
if(new URLSearchParams(location.search).has('slashFeatured')){
 const album=albums.find(a=>a.title==='Clockwork Confetti')!;
 const track=tracks.find(t=>t.id===album.track_ids[0])!;
 track.artist+=' feat. Guest musician';
 artists.unshift({id:'local/artist/slash-guest',name:'Guest musician',portrait:null,album_ids:[album.id],track_ids:[track.id]});
}
if(new URLSearchParams(location.search).has("consistency")){albums[0].release_type="single";albums[0].release_type_source="file_tag";tracks[1].cover_art_path=albums[1].cover;}
if (new URLSearchParams(location.search).has("duplicates")) {
  const original = tracks[0];
  const copy = {
    ...original,
    id: tracks.reduce((max, track) => Math.max(max, track.id), 0) + 1,
    stable_id: "fixture-duplicate",
    path: "/fixture/Duplicates/Song.mp3",
    audio_quality: { format: "MP3", lossless: false, sample_rate: 44100, bit_depth: null, bitrate: 128, channels: 2 },
  } satisfies Track;
  tracks.push(copy);
  albums[0].track_ids.push(copy.id);
  albums[0].duration += copy.duration;
  artists[0].track_ids.push(copy.id);
}
const library: Library = {
  tracks,
  albums,
  artists,
  genres: ["Electronic", "Alternative", "Rock"].map((name) => ({
    id: `genre/${name}`,
    name,
    track_ids: tracks.filter((t) => t.genre === name).map((t) => t.id),
    album_ids: albums.filter((a) => a.genre === name).map((a) => a.id),
  })),
  sources: [
    {
      id: 1,
      display_name: "Test library",
      kind: "reference",
      enabled: true,
      path: "/fixture",
      available: true,
      last_error: null,
    },
  ],
};
let icloud:ICloudStatus={phase:'idle',automatic:false,connected:false,detected:true,folder:null,last_saved:null,copies:[],completed:0,total:0,waiting:0,message:null};
let integrationStatus = {
  config: { discord_enabled: false, discord_client_id: "", lastfm_enabled: false, lastfm_username: null },
  discord: "Off", lastfm: "Off", queued: 0,
};
let fixtureModelStarted=0,fixtureModelInstalled=false;
const fixtureDepthModels={f32:{ready:true,started:0,total:99188950},f16:{ready:false,started:0,total:49819122}};
const fixtureStemModels={
  mel_band_roformer:{ready:false,started:0,total:464050097},
  htdemucs:{ready:false,started:0,total:180534758},
  htdemucs6s:{ready:false,started:0,total:258159781},
};
let player: Playback = { ...emptyPlayback };
if(new URLSearchParams(location.search).has('lyrics'))player={...player,track:tracks[0],queue:tracks.slice(0,2),queue_index:0,position:5,is_playing:false};
let preferences:Preferences={...defaultPreferences,display_name:"Henry",onboarding_version:1,...(JSON.parse(localStorage.getItem("musicos-fixture-preferences")??"null")??{})};
let savedCollections: import("./types").SavedCollection[]=JSON.parse(localStorage.getItem("musicos-fixture-collections")??"[]");
let metadataSuggestions=tracks.slice(0,3).map(t=>({track_id:t.id,current_title:t.title,current_artist:t.artist,current_album:t.album,current_year:t.year,current_artwork:t.cover_art_path,revision:1,candidate_token:String(t.id),candidate:{title:t.title,artist:t.artist,album:`${t.album} (Deluxe)`,year:2012,confidence:.82,recording_mbid:'example-recording',release_mbid:'example-release',artwork_path:albums[1].cover}}));
let metadataHistory:import('./types').MetadataHistory[]=[];
export async function fixtureCall(
  command: string,
  args: unknown,
): Promise<unknown> {
  const a = (args ?? {}) as Record<string, any>;
  const diagnostics=window as typeof window & {__musicosCalls?:{command:string;at:number;args:unknown}[]};
  (diagnostics.__musicosCalls??=[]).push({command,at:performance.now(),args});
  switch (command) {
    case 'lyrics':return (await import('./lyricsFixture')).lyricsFixture(a.request);
    case 'extensions':return (await import('./extensionFixture')).extensionFixture(a.request);
    case 'lyric_translation':return (await import('./extensionFixture')).translationFixture(a.request);
    case 'metadata_status': return {cached:8,checking:a.retry?2:0,unavailable:2,retryable:a.retry?0:2};
    case 'sparklist': {
      if(new URLSearchParams(location.search).has('sparkSetup')){
       const request=a.request,base={beta:!!preferences.sparklist_beta,installed:fixtureModelInstalled,ready:fixtureModelInstalled,staged_available:true,reason:null,download_bytes:281234043,analyzed:0,available:tracks.length,analyzed_ids:[],preview:null,items:savedCollections,chosen_id:null};
       if(request.action==='install_staged'){if(!preferences.sparklist_beta)throw Error('Enable audio Sparklists first.');fixtureModelStarted=Date.now();}
       if(request.action==='cancel_install'){fixtureModelStarted=0;return {...base,installation:{running:false,error:'Model installation cancelled',copied:0,total:281234043}};}
       if(request.action==='remove_model'){fixtureModelInstalled=false;fixtureModelStarted=0;}
       if(fixtureModelStarted&&Date.now()-fixtureModelStarted>100){fixtureModelInstalled=true;fixtureModelStarted=0;}
       return {...base,installed:fixtureModelInstalled,ready:fixtureModelInstalled,installation:{running:!!fixtureModelStarted,error:null,copied:fixtureModelInstalled?281234043:0,total:281234043}};
      }

      if(!new URLSearchParams(location.search).has('sparkReady'))return {ready:false,reason:'The music model is awaiting listening evaluation and a reviewed release download. Audio generation is unavailable.',download_bytes:277183168,analyzed:0,available:tracks.filter(t=>t.available).length,analyzed_ids:[],preview:null,items:savedCollections,chosen_id:null};
      // Explicit development fixture only; no production model-validation bypass.
      const ids=tracks.filter(t=>t.available).map(t=>t.id),r=a.request;
      const base={ready:true,beta:true,reason:null,download_bytes:277183168,analyzed:ids.length,available:ids.length,analyzed_ids:ids,preview:null,items:savedCollections,chosen_id:null};
      const art='vibe/'+btoa(JSON.stringify({version:2,hue:245,energy:.4,shape:1,seed:123,variant:0,tempo:100})).replaceAll('+','-').replaceAll('/','_').replaceAll('=','');
      if(r.action==='choose')return {...base,chosen_id:ids[0]};
      if(r.action==='preview'){const options=r.generation.refinement;const seeds=options?.seed_ids?.length?options.seed_ids:[r.generation.seed??ids[0]];let result=[...seeds,...ids.filter(id=>!seeds.includes(id))].filter(id=>!r.generation.less_like.includes(id)&&!options?.excluded_ids?.includes(id)&&!options?.kept?.some((k:any)=>k.track_id===id)).slice(0,r.generation.target_count??25);for(const kept of [...(options?.kept??[])].sort((a:any,b:any)=>a.position-b.position))result.splice(kept.position,0,kept.track_id);return {...base,generated_artwork:art,preview:{track_ids:result.slice(0,r.generation.target_count??25),configuration:r.generation,analyzed:ids.length,available:ids.length,generation_version:'fixture-only'}};}
      if(r.action==='replace'){const next=ids.find(id=>!r.preview.track_ids.includes(id)&&!r.generation.refinement?.excluded_ids.includes(id));if(next===undefined)throw new Error('No other analyzed song is available');const config={...r.generation,refinement:{...r.generation.refinement,excluded_ids:[...(r.generation.refinement?.excluded_ids??[]),r.track_id]}};return {...base,generated_artwork:art,preview:{...r.preview,configuration:config,track_ids:r.preview.track_ids.map((id:number)=>id===r.track_id?next:id)}};}
      if(r.action==='save'){savedCollections.push({id:`audio/${Date.now()}`,name:r.name,kind:'audio',spark:null,track_ids:r.preview.track_ids,artwork_choice:r.artwork_choice,target_count:r.generation.target_count??25});localStorage.setItem('musicos-fixture-collections',JSON.stringify(savedCollections));return {...base,items:savedCollections};}
      return base;
    }
    case 'depth_setup': {
      const variant=(a.variant??preferences.artwork_depth_model)==='f16'?'f16':'f32';
      const model=fixtureDepthModels[variant];
      if(a.action==='install')model.started=Date.now();
      if(a.action==='cancel'||a.action==='remove')model.started=0;
      if(a.action==='remove')model.ready=false;
      if(model.started&&Date.now()-model.started>100){model.started=0;model.ready=true;}
      return {supported:true,ready:model.ready,running:!!model.started,downloaded:model.ready?model.total:0,total:model.total,error:null,revision:'fixture',variant};
    }
    case 'depth_artwork': return {fresh:new URLSearchParams(location.search).has('freshDepth'),photo:a.path,map:'data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256"><defs><radialGradient id="g"><stop stop-color="white"/><stop offset="1" stop-color="black"/></radialGradient></defs><rect width="256" height="256" fill="url(#g)"/></svg>')};
    case 'stem_setup': {
      const model=fixtureStemModels[a.variant as keyof typeof fixtureStemModels];
      if(a.action==='install')model.started=Date.now();
      if(a.action==='cancel'||a.action==='remove')model.started=0;
      if(a.action==='remove')model.ready=false;
      if(model.started&&Date.now()-model.started>100){model.started=0;model.ready=true;}
      return {supported:true,ready:model.ready,running:!!model.started,downloaded:model.ready?model.total:0,total:model.total,error:null};
    }
    case 'artwork_performance': return;
    case 'audio_tempos': return {running:false,tempos:JSON.parse(localStorage.getItem('musicos-fixture-analysis')??'[]')};
    case 'audio_analysis': return {running:false,paused:false,processed:0,total:0,features:JSON.parse(localStorage.getItem('musicos-fixture-analysis')??'[]'),errors:[]};
    case 'audio_specs': return {format:'FLAC',sample_rate:44100,bit_depth:16,bitrate:900,channels:2,lossless:true};
    case 'organize_files': {if(a.action==='preview')return {token:'fixture-preview',moves:library.tracks.slice(0,3).map(t=>({id:t.id,from:t.path,to:`/fixture/${t.artist}/${t.album}/${t.path.split('/').pop()}`})),skipped:0,undo_available:0};return {count:3};}
    case 'library_source': {const source=library.sources.find(s=>s.id===a.id);if(!source)throw new Error('Folder no longer exists');source.enabled=a.enabled;return;}
    case 'forget_source': {
      const source=library.sources.find(s=>s.id===a.id);
      if(!source||source.enabled!==false||a.token)throw new Error('Folder cannot be forgotten in browser preview');
      const songs=library.tracks.filter(track=>track.path.startsWith(source.path+'/'));
      return {id:source.id,name:source.display_name,path:source.path,songs:songs.length,favorites:songs.filter(track=>track.favorited).length,memberships:0,token:'fixture-forget'};
    }
    case "toggle_favorite": {const track=tracks.find(t=>t.id===a.trackId);if(!track)throw new Error('Song no longer exists');track.favorited=!track.favorited;return track.favorited;}
    case "collections": {
      const r=a.request;
      const nextAddOrder=()=>1+Math.max(0,...savedCollections.map(item=>item.last_added_order??0));
      if(r){
        if(r.action==='create'||r.action==='create_spark')savedCollections.push({id:`${r.action==='create'?'playlist':'spark'}/${Date.now()}`,name:(r.name??r.definition.name).trim(),track_ids:r.track_ids??[],last_added_order:r.action==='create'&&r.track_ids?.length?nextAddOrder():undefined,spark:r.definition??null,kind:r.action==='create'?'manual':'rule',description:'',artwork:null,artwork_choice:r.artwork_choice??'playlist/tritower'});
        else {const item=savedCollections.find(c=>c.id===r.id);if(!item)throw new Error('Collection no longer exists');if(r.action==='delete')savedCollections=savedCollections.filter(c=>c.id!==r.id);if(r.action==='rename')item.name=r.name.trim();if(r.action==='describe')item.description=r.description;if(r.action==='length')item.target_count=r.target_count;if(r.action==='cover')item.artwork_choice=r.artwork_choice;if(r.action==='update_spark'){item.spark=r.definition;item.name=r.definition.name;}if(r.action==='add'){const ids=[...new Set<number>([...item.track_ids,...r.track_ids])];if(ids.length>item.track_ids.length)item.last_added_order=nextAddOrder();item.track_ids=ids;}if(r.action==='remove')item.track_ids=item.track_ids.filter(id=>!r.track_ids.includes(id));if(r.action==='reorder')item.track_ids=r.track_ids;}
        localStorage.setItem('musicos-fixture-collections',JSON.stringify(savedCollections));
      }
      return savedCollections.map(c=>c.spark?{...c,track_ids:tracks.filter(t=>c.spark!.rules.every(rule=>rule.field==='favorited'?t.favorited:String(t[rule.field as keyof Track]).toLowerCase().includes(rule.value.toLowerCase()))).map(t=>t.id)}:{...c});
    }

    case "icloud_sync": {
      const r=a.request;const now=Date.now()/1000;
      if(r.action==='connect')icloud={...icloud,connected:true,automatic:true,last_saved:now,folder:'iCloud Drive',message:null,copies:[{device:'3F2504E0-4F89-41D3-9A0C-0305E82C3301',name:'Henry’s iPhone',songs:42,updated:now-3600,current:false}]};
      if(r.action==='automatic')icloud={...icloud,automatic:r.enabled};
      if(r.action==='sync')icloud={...icloud,last_saved:now,message:`${tracks.length} songs in sync in their original quality.`};
      if(r.action==='disconnect')icloud={...icloud,connected:false,automatic:false,folder:null,last_saved:null,copies:[],message:null};
      return icloud;
    }
    case "integration_status": return integrationStatus;
    case "integration_action":
      if (a.request.action !== "configure") throw new Error("Open musicOS desktop to connect your account.");
      if (a.request.discord_enabled && !/^\d{17,20}$/.test(a.request.discord_client_id)) throw new Error("Enter the Application ID from your Discord developer application.");
      if (a.request.lastfm_enabled) throw new Error("Connect Last.fm before enabling scrobbling.");
      integrationStatus = { ...integrationStatus, config: { ...integrationStatus.config, ...a.request }, discord: a.request.discord_enabled ? "Browser preview · open musicOS desktop to connect" : "Off" };
      return { status: integrationStatus, auth_url: null };
    case 'mini_resize':localStorage.setItem('musicos-fixture-window-size',JSON.stringify(a));return undefined;
    case "bootstrap_state":
      if(new URLSearchParams(location.search).has("newUser")&&!localStorage.getItem("musicos-fixture-setup-version"))preferences={...preferences,display_name:"",onboarding_version:Number(localStorage.getItem("musicos-fixture-setup-version")??0)};
      return {preferences,playback:player,task:emptyTask};
    case "library_ready":return undefined;
    case "bootstrap":
      return { library, preferences, playback: player, task: emptyTask };
    case "refresh_library":
      return new URLSearchParams(location.search).has("newUser")?{tracks:[],albums:[],artists:[],genres:[],sources:[]}:{...library};
    case "remove_duplicate_tracks": {
      const selected = new Set<number>(a.trackIds);
      let count = 0;
      for (let i = tracks.length - 1; i >= 0; i--) {
        const track = tracks[i];
        if (!selected.has(track.id)) continue;
        tracks.splice(i, 1);
        for (const album of albums) {
          if (!album.track_ids.includes(track.id)) continue;
          album.track_ids = album.track_ids.filter(id => id !== track.id);
          album.duration -= track.duration;
        }
        count++;
      }
      for (const item of [...artists, ...library.genres, ...savedCollections]) {
        item.track_ids = item.track_ids.filter(id => !selected.has(id));
      }
      library.tracks = [...tracks];
      return count;
    }
    case "save_preferences":
      preferences = a.preferences;
      if(preferences.onboarding_version)localStorage.setItem("musicos-fixture-setup-version",String(preferences.onboarding_version));
      localStorage.setItem(
        "musicos-fixture-preferences",
        JSON.stringify(preferences),
      );
      return preferences;
    case 'mini_player': case 'window_pin': return;
    case 'apple_enrichment': {const {appleFixture}=await import('./appleFixture');return appleFixture((a as any).request);}
    case "album_info":return new URLSearchParams(location.search).has('contributors')?{description:'An imaginary orchestra of teacups, paper kites, and clockwork jellyfish. '.repeat(20),source_url:'https://example.com/fictional-library/teacup-parade'}:{description:null,source_url:null};
    case "artist_info":
      return {
        lookup_status: new URLSearchParams(location.search).get('profiles')==='pending'?'loading':'cached',
        biography:new URLSearchParams(location.search).has('longBiography')?("Moonspindle combines electronic music, ambient textures, and cinematic arrangements. Their records include Hush, We’re Dreaming in Teacups and Teacup Parade. ".repeat(15)+"\n\nThis final paragraph must remain readable when expanded."):
          "Moonspindle is an imaginary orchestra of clockwork jellyfish from the floating village of Teacup Bay. Led by Professor Puddle and Captain Confetti, the ensemble plays paper trumpets and moon-powered kazoos. Their fictional records include Hush, We’re Dreaming in Teacups and Teacup Parade.",
        portrait:
          a.name === "Moonspindle" ? fixtureAssets["assets/artists/moonspindle.png"] : null,
        source_url: "https://example.com/fictional-library/moonspindle",
        artist_mbid: "fixture",
      };
    case "artwork_palette":
      return {
        swatches:["#1a6944","#dea72b","#23589a"],
        background: "#c8ded9",
        accent: "#20574d",
        blob: "#55937a",
        text: "#12202a",
      };
    case 'audition': {const key='musicos-fixture-audition';if(a.action==='start')sessionStorage.setItem(key,JSON.stringify({track_id:a.trackId,at:Date.now()}));if(a.action==='stop')sessionStorage.removeItem(key);const saved=JSON.parse(sessionStorage.getItem(key)??'null');const position=saved?(Date.now()-saved.at)/1000:0;return {preview:saved&&position<30?{track_id:saved.track_id,position,duration:30,preparing:false}:null,error:null};}
    case "playback": {
      const action = a.action;
      if (action.type === "play") {
        player = {
          ...player,
          queue: action.ids.map((id: number) =>
            tracks.find((t) => t.id === id),
          ),
          queue_entry_ids:action.ids.map((_:number,i:number)=>i+1),
          queue_index: action.start_index,
          is_playing: true,
          position: 0,
        };
        player.track = player.queue[action.start_index];
      }
      if(action.type==='play_next'||action.type==='add_to_queue') {
        const song=tracks.find(t=>t.id===action.id);
        if(song){const queue=[...player.queue],keys=[...(player.queue_entry_ids??queue.map((_,i)=>i+1))],at=action.type==='play_next'?(player.queue_index??-1)+1:Math.max((player.queue_index??-1)+1,Math.min(queue.length,action.index??queue.length));queue.splice(at,0,song);keys.splice(at,0,Math.max(0,...keys)+1);player={...player,queue,queue_entry_ids:keys};}
      }
      if (action.type === "toggle")
        player = { ...player, is_playing: !player.is_playing };
      if (action.type === "next" || action.type === "previous") {
        const index =
          ((player.queue_index ?? 0) +
            (action.type === "next" ? 1 : -1) +
            player.queue.length) %
          player.queue.length;
        player = { ...player, queue_index: index, track: player.queue[index] };
      }
      if (action.type === "seek")
        player = { ...player, position: action.position };
      if (action.type === "volume")
        player = { ...player, volume: action.volume };
      if (action.type === "shuffle")
        player = { ...player, shuffle: !player.shuffle };
      if (action.type === "repeat")
        player = {
          ...player,
          repeat:
            player.repeat === "none"
              ? "all"
              : player.repeat === "all"
                ? "one"
                : "none",
        };
      if (action.type === "select")
        player = {
          ...player,
          queue_index: action.index,
          track: player.queue[action.index],
        };
      if(action.type==='remove'&&action.index>=0&&action.index<player.queue.length) {
        const queue=player.queue.filter((_,index)=>index!==action.index),entries=player.queue_entry_ids?.filter((_,index)=>index!==action.index);
        let index=player.queue_index;
        if(index!==null){if(action.index<index)index--;else if(action.index===index)index=queue.length?Math.min(index,queue.length-1):null;}
        player={...player,queue,queue_entry_ids:entries,queue_index:index,track:index===null?null:queue[index],is_playing:queue.length>0&&player.is_playing};
      }
      if(action.type==='move') {const entries=[...(player.queue_entry_ids??player.queue.map((_,i)=>i+1))];const [key]=entries.splice(action.from,1);entries.splice(action.to,0,key);player={...player,queue_entry_ids:entries};const q=[...player.queue],current=player.queue_index;const [song]=q.splice(action.from,1);if(song)q.splice(action.to,0,song);let index=current;if(index!==null){if(index===action.from)index=action.to;else if(action.from<index&&action.to>=index)index--;else if(action.from>index&&action.to<=index)index++;}player={...player,queue:q,queue_index:index};}
      if(action.type==='clear_upcoming')player={...player,queue:player.queue.slice(0,(player.queue_index??-1)+1),queue_entry_ids:player.queue_entry_ids?.slice(0,(player.queue_index??-1)+1)};
      if(action.type==='dj_mode')player={...player,dj_mode:action.enabled,shuffle:action.enabled?false:player.shuffle};
      return player;
    }
    case 'home_activity': return JSON.parse(localStorage.getItem('musicos-fixture-home-activity')??(new URLSearchParams(location.search).has('homeActivity')?'{"frequent":[{"id":1,"plays":7},{"id":13,"plays":3}],"recent":[1,13,2]}':'{"frequent":[],"recent":[]}'));
    case 'spark_recommendations': return savedCollections.filter(c=>c.kind==='audio'&&c.track_ids.some(id=>tracks.some(t=>t.id===id&&t.available))).slice().sort((x,y)=>Number(y.track_ids.includes(a.current))-Number(x.track_ids.includes(a.current))||x.id.localeCompare(y.id)).slice(0,3).map(c=>({id:c.id,reason:c.track_ids.includes(a.current)?'Includes what’s playing':'From your recent listening'}));
    case 'playlist_suggestions': {if(new URLSearchParams(location.search).has('sparkSetup'))return {ids:[],state:fixtureModelInstalled?'analysis':'setup',message:fixtureModelInstalled?'Prepare songs to get suggestions.':'Audio suggestions use the local Sparklist model.'};const item=savedCollections.find(c=>c.id===a.id);return {ids:item?.track_ids.length?tracks.filter(t=>!item.track_ids.includes(t.id)).slice(0,10).map(t=>t.id):[],state:item?.track_ids.length?'ready':'empty',message:item?.track_ids.length?'Suggested from this playlist’s sound.':'Choose a starting song.'};}
    case 'metadata_files': return a.action==='inspect'?{values:tracks.filter(t=>a.ids.includes(t.id)).map(t=>({...t,revision:1})),files:a.writeFiles?{backup_bytes:120000,files:tracks.filter(t=>a.ids.includes(t.id)).map(t=>({path:t.path,format:'FLAC'})),supported_fields:['Title','Artist','Album','Album artist','Genre','Year','Track and disc numbers']}:null}:{jobs:[]};
    case 'album_metadata': {const r=a.request;if(r.action==='stage_cover'){
      const data='data:image/png;base64,'+r.image_data;const image=new Image();image.src=data;await image.decode();
      sessionStorage.setItem('musicos-fixture-imported-cover',data);return {imported_cover:{id:'fixture-imported',path:data,size:[image.naturalWidth,image.naturalHeight]}};
    }if(r.action==='apply_cover'||r.action==='apply_positions'){
      const album=library.albums.find(album=>album.id===r.album_id);if(!album)throw new Error('Album unavailable');
      const cover=r.action==='apply_cover'?sessionStorage.getItem('musicos-fixture-imported-cover'):null;
      const positions=new Map<number,Record<string,number>>((r.positions??[]).map(({track_id,...fields}:any)=>[track_id,fields]));
      const changes=tracks.filter(t=>album.track_ids.includes(t.id)&&(cover||positions.has(t.id))).map(t=>{
       const before={...t};Object.assign(t,cover?{cover_art_path:cover}:positions.get(t.id));return {track_id:t.id,before,after:{...t},current:null,conflict:false};
      });if(cover)album.cover=cover;
      const history_id=Date.now();metadataHistory.unshift({id:history_id,created_at:Date.now()/1000,undone:false,conflict:false,changes});return {count:changes.length,history_id};
    }const ignored=JSON.parse(localStorage.getItem('musicos-fixture-ignored')??'[]') as typeof metadataSuggestions;const visible=metadataSuggestions.filter(s=>!ignored.some(i=>i.track_id===s.track_id&&i.candidate_token===s.candidate_token));const albums=library.albums.filter(album=>visible.some(s=>album.track_ids.includes(s.track_id))&&`${album.title} ${album.artist}`.toLowerCase().includes((r.search??'').toLowerCase())).map(album=>{const rows=album.track_ids.map(id=>{const t=tracks.find(t=>t.id===id)!;const candidate=visible.find(s=>s.track_id===id);return {track_id:id,current:{...t,revision:1},candidate:candidate?.candidate??null,candidate_token:candidate?.candidate_token};});return {album_id:album.id,title:album.title,artist:album.artist,cover:album.cover,rows,token:JSON.stringify(rows)};});if(r.action==='list')return {albums};if(new URLSearchParams(location.search).has('metadataIdentical')){
      const release=library.albums[0];
      if(r.action==='summary')return {album_ids:[release.id],states:{[release.id]:{state:'changes_available',changed_fields:0,cover_review:true}}};
      if(r.action==='detail'&&r.album_id===release.id){
        const rows=release.track_ids.map(id=>({track_id:id,current:{...tracks.find(t=>t.id===id)!,revision:1},
          candidate:{artwork_path:release.cover,confidence:1},art_comparison:'identical',changed_fields:[]}));
        return {album:{album_id:release.id,title:release.title,artist:release.artist,cover:release.cover,resolution:[1200,1200],
          status:'already_matches',changed_fields:0,rows,token:JSON.stringify(rows)}};
      }
    }if(r.action==='summary')return {album_ids:albums.map(album=>album.album_id)};if(r.action==='detail'){const album=albums.find(album=>album.album_id===r.album_id);if(album)return {album};const release=library.albums.find(album=>album.id===r.album_id);if(!release)throw new Error('This album is no longer in the library');const rows=release.track_ids.map(id=>({track_id:id,current:{...tracks.find(t=>t.id===id),revision:1},candidate:null}));return {album:{album_id:release.id,title:release.title,artist:release.artist,cover:release.cover,rows,token:JSON.stringify(rows)}};}const album=albums.find(album=>album.album_id===r.album_id);if(!album||album.token!==r.token)throw new Error('This album changed. Refresh the comparison.');const patches=new Map<number,Record<string,unknown>>();let cover:string|null=null;
      for(const choice of r.rows){const suggestion=visible.find(s=>s.track_id===choice.track_id);if(!suggestion)throw new Error('No match was suggested for this song');const patch=patches.get(choice.track_id)??{};for(const field of choice.fields){if(field==='artwork')cover=suggestion.candidate.artwork_path;else patch[field]=(suggestion.candidate as any)[field];}patches.set(choice.track_id,patch);}
      if(cover){for(const id of album.rows.map(row=>row.track_id))patches.set(id,{...patches.get(id),cover_art_path:cover});const release=library.albums.find(release=>release.id===r.album_id);if(release)release.cover=cover;}
      const changes=[...patches].map(([id,patch])=>{const t=tracks.find(t=>t.id===id)!;const before={...t};Object.assign(t,patch);return {track_id:id,before,after:{...t},current:null,conflict:false};});
      const history_id=Date.now();metadataHistory.unshift({id:history_id,created_at:Date.now()/1000,undone:false,conflict:false,changes});metadataSuggestions=metadataSuggestions.filter(s=>!patches.has(s.track_id));return {count:changes.length,history_id};}

    case "metadata_edit": {
      const changes=library.tracks.filter(t=>a.ids.includes(t.id)).map(t=>({track_id:t.id,before:{...t},after:{...t,...a.patch},current:null,conflict:false}));
      for(const track of library.tracks)if(a.ids.includes(track.id))Object.assign(track,a.patch);
      metadataHistory.unshift({id:Date.now(),created_at:Date.now()/1000,undone:false,conflict:false,changes});return a.ids.length;
    }
    case 'metadata_workspace':{
      const r=a.request;
      const ignored=JSON.parse(localStorage.getItem('musicos-fixture-ignored')??'[]') as typeof metadataSuggestions;
      if(r.action==='ignored'){const rows=ignored.filter(s=>`${s.current_title} ${s.current_artist}`.toLowerCase().includes((r.search??'').toLowerCase()));return {items:rows.slice(r.offset??0,(r.offset??0)+50),total:rows.length,offset:r.offset??0};}
      if(r.action==='restore'){localStorage.setItem('musicos-fixture-ignored',JSON.stringify(ignored.filter(s=>s.track_id!==r.trackId||s.candidate_token!==r.fingerprint)));return {};}
      if(r.action==='ignore'){const s=metadataSuggestions.find(s=>s.track_id===r.trackId);if(!s||s.candidate_token!==r.token||s.revision!==r.revision)throw new Error('This suggestion changed. Refresh the comparison.');localStorage.setItem('musicos-fixture-ignored',JSON.stringify([...ignored.filter(i=>i.track_id!==s.track_id),{...s,candidate_identity:s.candidate_token}]));return {};}
      if(r.action==='history')return {history:metadataHistory};
      if(r.action==='undo'){const h=metadataHistory.find(h=>h.id===r.id);if(h){for(const c of h.changes){const t=tracks.find(t=>t.id===c.track_id);if(t)Object.assign(t,c.before);}h.undone=true;}return {history:metadataHistory};}
      if(r.action==='apply'||r.action==='dismiss'){const s=metadataSuggestions.find(s=>s.track_id===r.trackId);if(!s||s.candidate_token!==r.token||s.revision!==r.revision)throw new Error('This suggestion changed. Refresh the comparison.');
       if(r.action==='apply'){const t=tracks.find(t=>t.id===s.track_id)!;const before={...t};for(const field of r.fields??[])Object.assign(t,{[field==='artwork'?'cover_art_path':field]:s.candidate[field==='artwork'?'artwork_path':field as keyof typeof s.candidate]});metadataHistory.unshift({id:Date.now(),created_at:Date.now()/1000,undone:false,conflict:false,changes:[{track_id:t.id,before,after:{...t},current:null,conflict:false}]});}
       metadataSuggestions=metadataSuggestions.filter(s=>s.track_id!==r.trackId);
      }
      const filtered=metadataSuggestions.filter(s=>!ignored.some(i=>i.track_id===s.track_id&&i.candidate_token===s.candidate_token)).filter(s=>`${s.current_title} ${s.current_artist} ${s.current_album}`.toLowerCase().includes((r.search??'').toLowerCase()));return {items:filtered.slice(r.offset??0,(r.offset??0)+50),total:filtered.length,offset:r.offset??0};
    }
    case "metadata_review":
      return [];
    case "cancel_search": return [];
    case "activity_jobs": return JSON.parse(localStorage.getItem("musicos-fixture-activity-jobs") ?? "[]");
    case "track_waveform": return {low:Array.from({length:128},(_,i)=>30+i%17*10),mid:Array.from({length:128},(_,i)=>20+i%11*8),high:Array.from({length:128},(_,i)=>5+i%7*5)};
    case "cancel_task":
      return;
    case "wifi_sync": {
      const request=args as {action:string;trackIds?:number[];peerId?:string;copyFormat?:import("./Devices").CopyFormat};
      if(request.action==='start'){fixtureWifi.running=true;fixtureWifi.format=request.copyFormat??'original';fixtureWifi.preparation=new URLSearchParams(location.search).has('preparing')?{preparing:true,completed:42,total:508,current:'Fixture song',error:null,format:fixtureWifi.format}:undefined;fixtureWifi.selected_ids=request.trackIds??[];fixtureWifi.track_count=fixtureWifi.selected_ids.length;fixtureWifi.bytes_total=fixtureWifi.track_count*5000000;}
      if(request.action==='stop'){fixtureWifi.running=false;fixtureWifi.pairing=null;fixtureWifi.preparation=undefined;}
      if(request.action==='pair')fixtureWifi.pairing={link:'musicos://pair?fixture=1',qr:'<svg xmlns="http://www.w3.org/2000/svg" width="220" height="220"><rect width="220" height="220" fill="white"/><text x="20" y="110">Fixture pairing</text></svg>',expires_at:Date.now()/1000+120};
      return {...fixtureWifi};
    }
    case "device":
      return {
        target: "http://127.0.0.1:18080",
        connected: false,
        error: "No test device connected.",
        preview: { running: false },
      };
    case "discover":
      return [
        {
          id: "apple/album/100",
          kind: "album",
          title: "Online album",
          artist: "Online artist",
          artist_id: "apple/artist/200",
          album_id: "apple/album/100",
          album: "Online album",
          cover: null,
          genre: "Electronic",
          duration: null,
          track_number: null,
          store_url: "https://music.apple.com/us/album/100",
          local: false,
        },
      ];
    default:
      throw Error(`Fixture command not supported: ${command}`);
  }
}

const fixtureWifi:import("./Devices").WifiStatus={running:false,vorbis_available:true,track_count:0,bytes_total:0,skipped:0,selected_ids:[],peers:[],pending:[],pairing:null,error:null};
