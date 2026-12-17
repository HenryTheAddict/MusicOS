export const albums = [
  {
    id: "currents", title: "Currents", artist: "Tame Impala", year: 2015, genre: "Psychedelic pop", hue: 347,
    colors: ["#ff827c", "#a73770", "#6136aa", "#301d4c"],
    tracks: [["Let It Happen", 125, true], ["The Less I Know the Better", 117, false]],
  },
  {
    id: "heaven", title: "Heaven knows", artist: "PinkPantheress", year: 2023, genre: "Pop", hue: 30,
    colors: ["#f4c78b", "#b57744", "#7d4b3c", "#372738"],
    tracks: [["Boy’s a liar Pt. 2", 133, true, "PinkPantheress & Ice Spice"]],
  },
  {
    id: "discovery", title: "Discovery", artist: "Daft Punk", year: 2001, genre: "Electronic", hue: 224,
    colors: ["#a6ddff", "#5474ff", "#b444a0", "#242758"],
    tracks: [["One More Time", 126, true], ["Digital Love", 125, true]],
  },
  {
    id: "blonde", title: "Blonde", artist: "Frank Ocean", year: 2016, genre: "R&B", hue: 145,
    colors: ["#b8e3ba", "#479a71", "#527c6b", "#233c3b"],
    tracks: [["Pink + White", 160, false], ["Ivy", 116, true]],
  },
  {
    id: "igor", title: "IGOR", artist: "Tyler, The Creator", year: 2019, genre: "Hip-hop", hue: 286,
    colors: ["#ffd3e9", "#c27bbb", "#743d83", "#36224c"],
    tracks: [["EARFQUAKE", 80, true], ["I THINK", 121, false]],
  },
];

export const tracks = albums.flatMap(album => album.tracks.map(([title, bpm, lossless, artist], index) => ({
  id: `${album.id}-${index}`, title, bpm, lossless, artist: artist ?? album.artist, album,
})));

export const captures = [
  ["desktop-albums", "desktop", "Albums", "Music library in a pink artwork-tinted desktop window"],
  ["desktop-lyrics", "desktop", "Word-synced lyrics", "Now Playing with album artwork beside synchronized lyrics"],
  ["desktop-album", "desktop", "Album page", "Deadbeat by Tame Impala with album artwork and a track list"],
  ["desktop-artist", "desktop", "Artist page", "PinkPantheress artist page with albums and songs"],
  ["desktop-visualizer", "desktop", "Visualizer", "Full-screen red visualizer with playback controls"],
  ["compact-albums", "compact", "Compact library", "Album library in a compact blue-tinted app window"],
  ["compact-tall", "compact", "Tall window", "Album library in a tall red-tinted app window"],
  ["handheld-home", "handheld", "Handheld home", "Handheld home with navigation rows and an album artwork preview"],
];

export const words = [
  "Let the room fall quiet",
  "There’s a color in the sound",
  "Watch it fill the spaces",
  "Let the rhythm come around",
];
