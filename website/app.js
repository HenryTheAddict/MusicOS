import { albums, captures, tracks, words } from "./library.js";
import { PreviewAudio } from "./preview-audio.js";

const $ = selector => document.querySelector(selector);
const all = selector => Array.from(document.querySelectorAll(selector));
const root = document.documentElement;
const systemDark = matchMedia("(prefers-color-scheme: dark)");
const systemMotion = matchMedia("(prefers-reduced-motion: reduce)");
const preview = new PreviewAudio();
const duration = 24;
const favorites = new Set();
const rules = new Set();
let trackIndex = 0;
let position = 0;
let playing = false;
let audioAttempt = 0;
let muted = false;
let shuffle = false;
let repeat = false;
let currentPanel = "lyrics";
let mixStart = null;
let blend = 0;
let lastFrame = 0;
let nextBeat = 0;
let beatStep = 0;
let frameId = 0;
let lastLyricStep;
let titleTimer;
let activeCaptures = captures;
let captureIndex = 0;
const motionReduced = () => systemMotion.matches || root.dataset.motion === "reduced";
const track = () => tracks[trackIndex];
const deckB = () => {
  const nextAlbum = albums[(albums.indexOf(track().album) + 1) % albums.length];
  return tracks.findIndex(candidate => candidate.album === nextAlbum);
};

function readPreference(key) {
  try { return localStorage.getItem(`musicos-${key}`); }
  catch { return null; }
}

function writePreference(key, value) {
  try { localStorage.setItem(`musicos-${key}`, value); }
  catch { /* The demo still works without storage. */ }
}

function element(tag, className, description) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (description != null) node.textContent = description;
  if (tag === "button") node.type = "button";
  return node;
}

function icon(name) {
  const node = element("span", "icon");
  node.style.setProperty("--icon", `url("assets/icons/${name}.svg")`);
  node.setAttribute("aria-hidden", "true");
  return node;
}

function setIcon(button, name, label) {
  button.replaceChildren(icon(name));
  if (label) button.setAttribute("aria-label", label);
}

function setPressed(button, active) {
  button.setAttribute("aria-pressed", String(active));
}

function reflectTheme() {
  const dark = root.dataset.theme ? root.dataset.theme === "dark" : systemDark.matches;
  setIcon($("#theme-toggle"), dark ? "Light mode" : "Dark Mode", `Switch to ${dark ? "Light" : "Dark"} mode`);
  if (currentPanel === "visualizer") drawVisualizer();
}

function setTheme(theme) {
  root.dataset.theme = theme;
  writePreference("theme", theme);
  reflectTheme();
}

function reflectMotion() {
  setPressed($("#motion-toggle"), motionReduced());
  $("#motion-toggle").disabled = systemMotion.matches;
  $("#motion-toggle").title = systemMotion.matches ? "Reduced Motion is enabled by your system" : "";
  if (currentPanel === "visualizer") drawVisualizer();
}

function toggleMotion() {
  if (systemMotion.matches) return;
  root.dataset.motion = motionReduced() ? "system" : "reduced";
  writePreference("motion", root.dataset.motion);
  reflectMotion();
}

function art(node, album) {
  const [a, b, c, d] = album.colors;
  const gradients = {
    currents: `radial-gradient(circle at 50% 45%, #fff 0%, ${a} 7%, ${b} 17%, transparent 20%), repeating-radial-gradient(ellipse at 53% -18%, ${d} 0 3%, ${c} 4%, ${a} 6%, ${b} 8%, ${d} 10%)`,
    heaven: `radial-gradient(ellipse at 64% 23%, ${a} 2%, transparent 46%), repeating-linear-gradient(119deg, transparent 0 9%, ${c} 10% 11%, transparent 13% 20%), linear-gradient(25deg, ${d}, ${b})`,
    discovery: `repeating-conic-gradient(from 27deg at 50% 52%, ${a} 0deg, ${b} 28deg, ${d} 50deg, ${c} 65deg, ${a} 90deg)`,
    blonde: `linear-gradient(171deg, transparent 54%, ${c} 55%, ${d} 100%), repeating-linear-gradient(88deg, transparent 0 7%, ${d} 8% 11%, transparent 12% 18%), linear-gradient(142deg, ${a}, ${b})`,
    igor: `radial-gradient(ellipse at 40% 62%, ${d} 0 17%, ${b} 18% 24%, ${c} 25% 33%, transparent 35%), repeating-conic-gradient(from 7deg at 49% 52%, ${a} 0 14deg, ${b} 16deg 30deg)`,
  };
  node.style.setProperty("--cover-background", d);
  node.style.setProperty("--cover-image", gradients[album.id]);
}

function cover(album) {
  const node = element("span", "cover");
  node.setAttribute("aria-hidden", "true");
  art(node, album);
  return node;
}

function makeLibrary() {
  $("#albums").replaceChildren(...albums.map(album => {
    const button = element("button", "album-choice");
    const caption = element("span");
    caption.append(element("strong", null, album.title), element("small", null, `${album.artist} · ${album.year}`));
    button.append(cover(album), caption, icon("play"));
    button.dataset.album = album.id;
    button.setAttribute("aria-label", `${album.title} by ${album.artist}`);
    button.addEventListener("click", () => {
      if (track().album !== album) selectTrack(tracks.findIndex(candidate => candidate.album === album));
      void play();
    });
    return button;
  }));
}

function renderTrack() {
  const { album, artist, title } = track();
  root.style.setProperty("--hue", album.hue);
  root.dataset.album = album.id;
  all(".album-choice").forEach(button => setPressed(button, button.dataset.album === album.id));
  const choices = tracks.flatMap((candidate, index) => candidate.album === album ? [new Option(candidate.title, index)] : []);
  $("#album-track").replaceChildren(...choices);
  $("#album-track").value = trackIndex;
  for (const prefix of ["active", "mini"]) {
    art($(`#${prefix}-art`), album);
    $(`#${prefix}-title`).textContent = title;
    $(`#${prefix}-artist`).textContent = artist;
  }
  renderFavorite();
  drawWaveform();
  renderDecks();
  announceVisualizer();
  renderProgress();
}

function selectTrack(index) {
  trackIndex = index;
  resetMix();
  seek(0);
  renderTrack();
}

function moveTrack(offset, ended = false) {
  if (ended && repeat) {
    seek(0);
    return;
  }
  if (offset < 0 && position > 3) {
    seek(0);
    return;
  }
  const step = shuffle ? 1 + Math.floor(Math.random() * (tracks.length - 1)) : offset;
  selectTrack((trackIndex + step + tracks.length) % tracks.length);
}

function renderFavorite() {
  const active = favorites.has(track().id);
  setPressed($("#heart"), active);
  setIcon($("#heart"), active ? "hearted" : "noheart", active ? "Remove track from favorites" : "Heart track");
  renderSparklist();
}

function updateAudio() {
  preview.setLevels(muted || !playing ? 0 : Number($("#volume").value) / 100, currentPanel === "dj" ? blend : 0);
}

function resetAudioClock() {
  preview.stop();
  nextBeat = 0;
  beatStep = Math.floor(position / (30 / track().bpm));
}

function renderPlaying() {
  setIcon($("#play"), playing ? "pause" : "play", playing ? "Pause preview" : "Play preview");
  updateAudio();
}

async function play() {
  if (playing) return;
  const attempt = ++audioAttempt;
  playing = true;
  lastFrame = performance.now();
  renderPlaying();
  startFrames();
  try {
    await preview.unlock();
    if (attempt === audioAttempt) {
      $("#audio-status").textContent = "";
      updateAudio();
    }
  } catch {
    if (attempt === audioAttempt) $("#audio-status").textContent = "Audio is unavailable; the visual demo can still play.";
  }
}

function pause() {
  audioAttempt++;
  playing = false;
  resetAudioClock();
  renderPlaying();
}

function seek(value) {
  position = Math.min(duration, Math.max(0, value));
  resetAudioClock();
  renderProgress();
  if (currentPanel === "visualizer") drawVisualizer();
}

function makeLyrics() {
  $("#lyric-lines").replaceChildren(...words.map((line, index) => {
    const button = element("button", "lyric-line");
    button.append(...line.split(" ").flatMap((word, offset) => [
      ...(offset ? [document.createTextNode(" ")] : []), lyricWord(word),
    ]));
    button.addEventListener("click", () => seek(index * 6));
    return button;
  }));
}

function lyricWord(word) {
  const wrapper = element("span", "lyric-word");
  const spacer = element("span", "lyric-spacer", word);
  spacer.setAttribute("aria-hidden", "true");
  wrapper.append(spacer, element("span", "lyric-text", word));
  return wrapper;
}

const svgNS = "http://www.w3.org/2000/svg";
function svg(name, attributes) {
  const node = document.createElementNS(svgNS, name);
  Object.entries(attributes).forEach(([key, value]) => node.setAttribute(key, value));
  return node;
}

function wavePath(seed) {
  return Array.from({ length: 64 }, (_, i) => {
    const pace = Math.sin(i * .105 + seed) ** 2;
    const variation = Math.sin(i * (1.95 + seed / 14)) ** 2;
    const height = 2.4 + 16 * (.3 + .7 * pace) * variation;
    return `M${i * 4 + 2} ${21 - height}v${height * 2}`;
  }).join("");
}

function drawWaveform() {
  const path = wavePath(trackIndex + 1);
  const mask = svg("clipPath", { id: "wave-progress" });
  mask.append(svg("rect", { id: "progress-clip", x: "0", y: "0", width: "0", height: "42" }));
  $("#waveform").replaceChildren(
    mask,
    svg("path", { d: path, stroke: "var(--muted)", "stroke-width": "1.8", "stroke-linecap": "round", opacity: ".48" }),
    svg("path", { d: path, stroke: "var(--accent)", "stroke-width": "2.2", "stroke-linecap": "round", "clip-path": "url(#wave-progress)" }),
  );
}

function renderProgress() {
  const seconds = Math.floor(position);
  const time = `0:${String(seconds).padStart(2, "0")}`;
  const seekInput = $("#seek");
  seekInput.value = position;
  seekInput.setAttribute("aria-valuetext", `${time} of 0:24`);
  $("#elapsed").textContent = time;
  $("#progress-clip")?.setAttribute("width", 256 * position / duration);
  const step = Math.floor(position * 5);
  if (step === lastLyricStep) return;
  lastLyricStep = step;
  const activeLine = Math.min(words.length - 1, Math.floor(position / 6));
  all(".lyric-line").forEach((line, index) => {
    const lineWords = Array.from(line.children);
    const lineTime = (position - index * 6) / 4.6;
    line.dataset.distance = Math.abs(index - activeLine);
    line.setAttribute("aria-current", String(index === activeLine));
    lineWords.forEach((word, wordIndex) => word.classList.toggle("sung", index === activeLine && lineTime >= wordIndex / lineWords.length));
  });
}

const canvas = $("#fluid");
const fluid = canvas.getContext("2d");

function drawVisualizer() {
  if (!fluid || currentPanel !== "visualizer") return;
  const scale = Math.min(devicePixelRatio, 2);
  const w = Math.floor(canvas.clientWidth * scale);
  const h = Math.floor(canvas.clientHeight * scale);
  if (!w || !h) return;
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const t = motionReduced() ? 0 : position;
  const [a, b, c, d] = track().album.colors;
  fluid.fillStyle = d;
  fluid.fillRect(0, 0, w, h);
  const beat = motionReduced() ? 0 : Math.sin(t * track().bpm / 60 * Math.PI * 2) * .035;
  [a, c, b].forEach((color, i) => {
    const x = w * (.5 + Math.sin(t * .43 + i * 2.4) * .43);
    const y = h * (.5 + Math.cos(t * .34 + i * 1.6) * .44);
    const gradient = fluid.createRadialGradient(x, y, 0, x, y, Math.hypot(w, h) * (.56 + beat));
    gradient.addColorStop(0, color);
    gradient.addColorStop(1, `${color}00`);
    fluid.fillStyle = gradient;
    fluid.fillRect(0, 0, w, h);
  });
}

function announceVisualizer() {
  const title = $("#visualizer-title");
  clearTimeout(titleTimer);
  title.textContent = `${track().title} · ${track().artist}`;
  title.classList.add("visible");
  titleTimer = setTimeout(() => title.classList.remove("visible"), 2400);
  drawVisualizer();
}

function renderDecks() {
  $("#decks").replaceChildren(...[track(), tracks[deckB()]].map((song, index) => {
    const deck = element("div", "deck");
    const caption = element("div");
    caption.append(element("strong", null, song.title), element("small", null, `Deck ${index ? "B" : "A"} · ${song.bpm} BPM`));
    deck.append(cover(song.album), caption);
    return deck;
  }));
  $("#mix-wave").replaceChildren(...[trackIndex, deckB()].map((index, i) => svg("path", {
    d: wavePath(index + 1), stroke: i ? tracks[index].album.colors[1] : "var(--accent)",
    "stroke-width": i ? "3.2" : "2", "stroke-linecap": "round",
  })));
  reflectBlend();
}

function reflectBlend() {
  $("#crossfader").value = Math.round(blend * 100);
  const waves = Array.from($("#mix-wave").children);
  waves[0]?.setAttribute("opacity", 1 - blend * .82);
  waves[1]?.setAttribute("opacity", .18 + blend * .82);
  updateAudio();
}

function resetMix() {
  mixStart = null;
  blend = 0;
  $("#mix-status").textContent = "Deck A";
  reflectBlend();
}

function tick(now) {
  frameId = 0;
  if (playing) {
    position += Math.min(now - lastFrame, 250) / 1000;
    if (position >= duration) {
      if (currentPanel === "dj") seek(0);
      else moveTrack(1, true);
    }
    const clock = preview.context;
    if (clock?.state === "running") {
      const interval = 30 / track().bpm;
      if (nextBeat < clock.currentTime) nextBeat = clock.currentTime + .015;
      while (nextBeat < clock.currentTime + .08) {
        preview.schedule(nextBeat, beatStep++, currentPanel === "dj" ? [trackIndex, deckB()] : [trackIndex], interval);
        nextBeat += interval;
      }
    }
    renderProgress();
    if (currentPanel === "visualizer" && !motionReduced()) drawVisualizer();
  }
  if (mixStart !== null) {
    blend = Math.min(1, Math.max(0, (now - mixStart) / 3200));
    reflectBlend();
    if (blend === 1) {
      mixStart = null;
      $("#mix-status").textContent = `Deck B · aligned at ${track().bpm} BPM`;
    }
  }
  lastFrame = now;
  if (playing || mixStart !== null) startFrames();
}

function startFrames() {
  if (!frameId) frameId = requestAnimationFrame(tick);
}

function setPanel(name, scroll = false) {
  if (currentPanel === "dj" && name !== "dj") resetMix();
  if (currentPanel !== name && (currentPanel === "dj" || name === "dj")) resetAudioClock();
  currentPanel = name;
  all("#studio-tabs button").forEach((button, index) => {
    const selected = button.getAttribute("aria-controls") === name;
    button.setAttribute("aria-selected", String(selected));
    button.tabIndex = selected ? 0 : -1;
    $(`#${button.getAttribute("aria-controls")}`).hidden = !selected;
    if (selected) $("#studio-tabs").style.setProperty("--segment", index);
  });
  setPressed($("#lyrics-shortcut"), name === "lyrics");
  setPressed($("#visualizer-shortcut"), name === "visualizer");
  if (name === "visualizer") announceVisualizer();
  if (scroll) $("#demo").scrollIntoView({ block: "start" });
}

const filters = {
  lossless: song => song.lossless,
  bpm: song => song.bpm >= 115,
  hearted: song => favorites.has(song.id),
  year: song => song.album.year >= 2015,
  genre: song => /pop|electronic/i.test(song.album.genre),
};

function renderSparklist() {
  const matches = tracks.filter(song => [...rules].every(rule => filters[rule](song)));
  $("#spark-count").textContent = `${matches.length} ${matches.length === 1 ? "track" : "tracks"}`;
  $("#spark-results").replaceChildren(...(matches.length ? matches.map(song => {
    const button = element("button");
    button.append(icon("play"), element("strong", null, song.title), element("small", null, `${song.artist} · ${song.bpm} BPM`));
    button.addEventListener("click", () => {
      selectTrack(tracks.indexOf(song));
      void play();
      $(`#spark-results [data-track="${song.id}"]`)?.focus({ preventScroll: true });
    });
    button.dataset.track = song.id;
    return button;
  }) : [element("p", null, "No tracks match these rules.")]));
}

const galleryCategories = { desktop: "Desktop", compact: "Compact", handheld: "Handheld" };
const lightbox = $("#lightbox");
function renderGallery(category) {
  activeCaptures = category === "all" ? captures : captures.filter(capture => capture[1] === category);
  $("#gallery").replaceChildren(...activeCaptures.map(([file, kind, title, description], index) => {
    const button = element("button", "gallery-item");
    button.setAttribute("aria-label", `Open ${title} screenshot`);
    const imageBox = element("span", "gallery-image");
    const thumbnail = element("img");
    thumbnail.src = `assets/screenshots/${file}.png`;
    thumbnail.alt = description;
    thumbnail.loading = "lazy";
    imageBox.append(thumbnail);
    const label = element("span");
    label.append(element("strong", null, title), element("small", null, galleryCategories[kind]));
    const caption = element("span", "gallery-caption");
    caption.append(label, icon("fullscreen"));
    button.append(imageBox, caption);
    button.addEventListener("click", () => {
      captureIndex = index;
      renderLightbox();
      lightbox.showModal();
    });
    return button;
  }));
}

function renderLightbox() {
  const [file, , title, description] = activeCaptures[captureIndex];
  $("#lightbox-title").textContent = title;
  $("#lightbox-image").src = `assets/screenshots/${file}.png`;
  $("#lightbox-image").alt = description;
  $("#gallery-position").textContent = `${captureIndex + 1} of ${activeCaptures.length}`;
  $("#gallery-prev").disabled = $("#gallery-next").disabled = activeCaptures.length < 2;
}

function stepGallery(offset) {
  captureIndex = (captureIndex + offset + activeCaptures.length) % activeCaptures.length;
  renderLightbox();
}

const command = $("#command");
const commandInput = $("#command-input");
const commands = [
  ["/theme light", "Apply Light mode", "Light mode", () => setTheme("light")],
  ["/theme dark", "Apply Dark mode", "Dark Mode", () => setTheme("dark")],
  ["/lyrics", "Show synchronized demo lyrics", "Lyrics", () => setPanel("lyrics", true)],
  ["/visualizer", "Show the album-color visualizer", "Visualizer", () => setPanel("visualizer", true)],
  ["/dj", "Open the dual-deck mixer", "DJmode", () => setPanel("dj", true)],
  ["/motion", "Toggle Reduced Motion", "Motion", toggleMotion],
  ...albums.map(album => [album.title, `${album.artist} · Album`, "Album", () => {
    selectTrack(tracks.findIndex(song => song.album === album));
    $("#demo").scrollIntoView({ block: "start" });
  }]),
  ...tracks.map((song, index) => [song.title, `${song.artist} · ${song.album.title}`, "Song", () => {
    selectTrack(index);
    $("#demo").scrollIntoView({ block: "start" });
  }]),
];

function renderCommands() {
  const query = commandInput.value.toLowerCase().trim();
  const matches = commands.filter(([title, detail]) => (`${title} ${detail}`.toLowerCase().includes(query)));
  $("#command-results").replaceChildren(...(matches.length ? matches.map(([title, detail, glyph, run]) => {
    const button = element("button");
    const label = element("span");
    label.append(element("strong", null, title), element("small", null, detail));
    button.append(icon(glyph), label);
    button.addEventListener("click", () => {
      command.close();
      run();
    });
    return button;
  }) : [element("p", null, "No results.")]));
}

function toggleCommand() {
  if (lightbox.open) return;
  if (command.open) {
    command.close();
    return;
  }
  commandInput.value = "";
  renderCommands();
  command.showModal();
  commandInput.focus();
}

const storedTheme = readPreference("theme");
if (["light", "dark"].includes(storedTheme)) root.dataset.theme = storedTheme;
if (readPreference("motion") === "reduced") root.dataset.motion = "reduced";
reflectTheme();
reflectMotion();
makeLibrary();
makeLyrics();
renderTrack();
renderPlaying();
renderGallery("all");
setIcon($("#previous"), "prev");
setIcon($("#next"), "next");
setIcon($("#shuffle"), "ShuffleOFF");
setIcon($("#repeat"), "RepeatOFF");
setIcon($("#gallery-prev"), "prev");
setIcon($("#gallery-next"), "next");
systemDark.addEventListener("change", reflectTheme);
systemMotion.addEventListener("change", reflectMotion);
new ResizeObserver(drawVisualizer).observe(canvas);
$("#theme-toggle").addEventListener("click", () => setTheme(root.dataset.theme === "dark" || (!root.dataset.theme && systemDark.matches) ? "light" : "dark"));
$("#motion-toggle").addEventListener("click", toggleMotion);
$("#play").addEventListener("click", () => playing ? pause() : void play());
$("#previous").addEventListener("click", () => moveTrack(-1));
$("#next").addEventListener("click", () => moveTrack(1));
$("#album-track").addEventListener("change", event => selectTrack(Number(event.target.value)));
$("#seek").addEventListener("input", event => seek(Number(event.target.value)));
$("#volume").addEventListener("input", updateAudio);
$("#mute").addEventListener("click", event => {
  muted = !muted;
  setPressed(event.currentTarget, muted);
  event.currentTarget.textContent = muted ? "Unmute" : "Mute";
  event.currentTarget.setAttribute("aria-label", muted ? "Unmute preview" : "Mute preview");
  updateAudio();
});
$("#heart").addEventListener("click", () => {
  const id = track().id;
  if (favorites.has(id)) favorites.delete(id);
  else favorites.add(id);
  renderFavorite();
});
$("#shuffle").addEventListener("click", event => {
  shuffle = !shuffle;
  setPressed(event.currentTarget, shuffle);
  setIcon(event.currentTarget, shuffle ? "ShuffleON" : "ShuffleOFF");
});
$("#repeat").addEventListener("click", event => {
  repeat = !repeat;
  setPressed(event.currentTarget, repeat);
  setIcon(event.currentTarget, repeat ? "RepeatON" : "RepeatOFF");
});

const studioTabs = all("#studio-tabs button");
studioTabs.forEach((button, index) => {
  button.addEventListener("click", () => setPanel(button.getAttribute("aria-controls")));
  button.addEventListener("keydown", event => {
    const offsets = { ArrowLeft: -1, ArrowRight: 1, Home: -index, End: studioTabs.length - 1 - index };
    if (!Object.hasOwn(offsets, event.key)) return;
    event.preventDefault();
    const next = studioTabs[(index + offsets[event.key] + studioTabs.length) % studioTabs.length];
    next.click();
    next.focus();
  });
});
$("#lyrics-shortcut").addEventListener("click", () => setPanel("lyrics"));
$("#visualizer-shortcut").addEventListener("click", () => setPanel("visualizer"));
$("#crossfader").addEventListener("input", event => {
  mixStart = null;
  blend = Number(event.target.value) / 100;
  reflectBlend();
  $("#mix-status").textContent = blend === 0 ? "Deck A" : blend === 1 ? "Deck B" : `Both decks · ${track().bpm} BPM`;
});
$("#automix").addEventListener("click", () => {
  if (blend === 1) blend = 0;
  mixStart = performance.now() - blend * 3200;
  reflectBlend();
  $("#mix-status").textContent = `Mixing · aligned at ${track().bpm} BPM`;
  void play();
  startFrames();
});
all("[data-rule]").forEach(button => button.addEventListener("click", () => {
  const { rule } = button.dataset;
  if (rules.has(rule)) rules.delete(rule);
  else rules.add(rule);
  setPressed(button, rules.has(rule));
  renderSparklist();
}));
all("[data-category]").forEach((button, index, buttons) => button.addEventListener("click", () => {
  buttons.forEach(item => setPressed(item, item === button));
  $("#gallery-filters").style.setProperty("--segment", index);
  renderGallery(button.dataset.category);
}));
$("#gallery-prev").addEventListener("click", () => stepGallery(-1));
$("#gallery-next").addEventListener("click", () => stepGallery(1));
lightbox.addEventListener("keydown", event => {
  if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
  event.preventDefault();
  stepGallery(event.key === "ArrowLeft" ? -1 : 1);
});
$("#command-toggle").addEventListener("click", toggleCommand);
commandInput.addEventListener("input", renderCommands);
command.addEventListener("keydown", event => {
  const results = all("#command-results button");
  if (event.key === "Enter" && event.target === commandInput && results.length) {
    event.preventDefault();
    results[0].click();
  } else if (["ArrowDown", "ArrowUp"].includes(event.key) && results.length) {
    event.preventDefault();
    const index = results.indexOf(document.activeElement);
    const delta = event.key === "ArrowDown" ? 1 : -1;
    results[index < 0 ? (delta > 0 ? 0 : results.length - 1) : (index + delta + results.length) % results.length].focus();
  }
});
document.addEventListener("keydown", event => {
  if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== "k") return;
  event.preventDefault();
  toggleCommand();
});
