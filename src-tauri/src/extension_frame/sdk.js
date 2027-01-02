(() => {
  'use strict';
  const handlers = new Map(), waiting = new Map(), early = [];
  let port = null, next = 1, translator = null, clock = { position: 0, playing: false, speed: 1, at: 0 }, latest = {};
  const send = message => port ? port.postMessage(message) : early.push(message);
  const ask = (method, ...args) => new Promise((resolve, reject) => {
    const id = next++;
    waiting.set(id, { resolve, reject });
    send({ id, method, args });
  });
  const emit = (event, value) => { for (const handler of handlers.get(event) ?? []) { try { handler(value); } catch (error) { console.error(error); } } };
  const on = (event, handler) => {
    if (!handlers.has(event)) handlers.set(event, new Set());
    handlers.get(event).add(handler);
    if (event in latest) queueMicrotask(() => handler(latest[event]));
    return () => handlers.get(event).delete(handler);
  };
  const applyTheme = theme => {
    const root = document.documentElement;
    for (const [name, value] of Object.entries(theme.colors)) root.style.setProperty(`--${name}`, value);
    root.style.fontSize = `${theme.scale * 16}px`;
    root.style.colorScheme = root.dataset.theme = theme.dark ? 'dark' : 'light';
  };
  const receive = async ({ data }) => {
    if (data.reply) {
      const job = waiting.get(data.reply);
      waiting.delete(data.reply);
      if (data.error !== undefined) job?.reject(new Error(data.error)); else job?.resolve(data.value);
    } else if (data.event) {
      latest[data.event] = data.value;
      if (data.event === 'theme') applyTheme(data.value);
      if (data.event === 'playback') clock = { ...data.value, at: performance.now() };
      emit(data.event, data.value);
    } else if (data.translate) {
      try {
        if (!translator) throw new Error('This extension did not register a translator.');
        const lines = await translator(data.request);
        if (!Array.isArray(lines) || lines.length !== data.request.lines.length) throw new Error('The translator must return one line for each line it receives.');
        send({ translated: data.translate, value: lines.map(String) });
      } catch (error) { send({ translated: data.translate, error: String(error?.message ?? error) }); }
    }
  };
  addEventListener('message', event => {
    if (event.source !== parent || port || event.data?.musicos !== 'connect') return;
    port = event.ports[0];
    port.onmessage = receive;
    for (const message of early.splice(0)) port.postMessage(message);
  });
  const report = error => send({ failed: String(error?.message ?? error) });
  addEventListener('error', event => report(event.error ?? event.message));
  addEventListener('unhandledrejection', event => report(event.reason));

  const api = {
    on,
    playback: {
      get: () => ask('playback.get'),
      position: () => clock.position + (clock.playing ? (performance.now() - clock.at) / 1000 * clock.speed : 0),
      artwork: () => ask('playback.artwork'),
      play: () => ask('playback.play'),
      pause: () => ask('playback.pause'),
      next: () => ask('playback.next'),
      previous: () => ask('playback.previous'),
      seek: seconds => ask('playback.seek', seconds),
      playSongs: (ids, start = 0) => ask('playback.playSongs', ids, start),
      queue: id => ask('playback.queue', id),
    },
    library: {
      search: (text, limit = 50) => ask('library.search', text, limit),
      songs: (offset = 0, limit = 200) => ask('library.songs', offset, limit),
    },
    lyrics: { get: () => ask('lyrics.get') },
    mods: {
      list: () => ask('mods.list'),
      get: id => ask('mods.get', id),
      set: (id, mods) => ask('mods.set', id, mods),
      stems: id => ask('mods.stems', id),
      waveform: id => ask('mods.waveform', id),
      beats: id => ask('mods.beats', id),
    },
    files: {
      save: (name, text) => ask('files.save', name, text),
      open: types => ask('files.open', types),
    },
    storage: {
      get: async (key, fallback) => (await ask('storage.get', key)) ?? fallback,
      set: (key, value) => ask('storage.set', key, value),
      remove: key => ask('storage.set', key, null),
    },
    ui: { toast: text => ask('ui.toast', String(text)), close: () => ask('ui.close'), icon: name => ask('ui.icon', name) },
    translate: handler => { translator = handler; },
  };
  for (const part of Object.values(api)) if (typeof part === 'object') Object.freeze(part);
  Object.defineProperty(window, 'musicos', { value: Object.freeze(api) });
  parent.postMessage({ musicos: 'ready' }, '*');
})();
