const phrases = [
  [0, 7, 12, 10, 0, 7, 15, 10],
  [0, 12, 7, 14, 3, 10, 12, 7],
  [0, 7, 12, 16, 2, 9, 14, 11],
  [0, 3, 7, 12, 5, 3, 10, 7],
  [0, 7, 10, 15, 3, 7, 12, 10],
];

export class PreviewAudio {
  context;
  voices = new Set();

  async unlock() {
    if (!this.context) {
      const Audio = window.AudioContext || window.webkitAudioContext;
      this.context = new Audio();
      this.master = this.context.createGain();
      this.master.gain.value = 0;
      this.master.connect(this.context.destination);
      this.channels = [this.context.createGain(), this.context.createGain()];
      this.channels.forEach(channel => channel.connect(this.master));
    }
    await this.context.resume();
  }

  setLevels(volume, blend) {
    if (!this.master) return;
    const now = this.context.currentTime;
    this.master.gain.setTargetAtTime(volume, now, .02);
    this.channels[0].gain.setTargetAtTime(Math.cos(blend * Math.PI / 2), now, .02);
    this.channels[1].gain.setTargetAtTime(Math.sin(blend * Math.PI / 2), now, .02);
  }

  stop() {
    if (!this.master) return;
    this.voices.forEach(voice => {
      voice.disconnect();
      voice.stop();
    });
    this.voices.clear();
  }

  schedule(time, step, tracks, beatDuration) {
    if (this.context?.state !== "running") return;
    tracks.forEach((track, deck) => {
      const pattern = phrases[track % phrases.length];
      const root = 130.81 * 2 ** (track / 12);
      this.tone(deck, time, root * 2 ** (pattern[step % pattern.length] / 12), beatDuration * .37, .15, "sine");
      if (step % 2 === 0) this.tone(deck, time, root / 2, beatDuration * .58, .13, "triangle");
    });
  }

  tone(deck, time, frequency, duration, volume, type) {
    const voice = this.context.createOscillator();
    const envelope = this.context.createGain();
    voice.type = type;
    voice.frequency.value = frequency;
    envelope.gain.setValueAtTime(.0001, time);
    envelope.gain.exponentialRampToValueAtTime(volume, time + .018);
    envelope.gain.exponentialRampToValueAtTime(.0001, time + duration);
    voice.connect(envelope).connect(this.channels[deck]);
    this.voices.add(voice);
    voice.onended = () => {
      this.voices.delete(voice);
      envelope.disconnect();
    };
    voice.start(time);
    voice.stop(time + duration);
  }
}
