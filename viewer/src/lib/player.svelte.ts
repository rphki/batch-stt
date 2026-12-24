import { audioUrl, convertedUrl, peaks } from './api';

const SPEEDS = [1, 1.25, 1.5, 2, 0.75];
export const BARS = 160;

/** Plays one recording at a time, whole or up to a given point. */
export class Player {
  position = $state(0);
  duration = $state(0);
  playing = $state(false);
  speed = $state(1);
  state = $state<'ready' | 'converting' | 'failed'>('ready');
  bars = $state<number[]>([]);

  #audio = new Audio();
  #id = '';
  #stopAt: number | null = null;
  #frame = 0;
  #start = 0;
  #wantsPlay = false;
  #blob = '';
  #attempt = 0;

  constructor() {
    this.#audio.preload = 'metadata';
    this.#audio.addEventListener('loadedmetadata', () => {
      this.duration = this.#audio.duration;
      this.state = 'ready';
      this.#audio.playbackRate = this.speed;
      if (this.#start) this.#audio.currentTime = this.#start;
      if (this.#wantsPlay) this.#play();
    });
    this.#audio.addEventListener('play', () => {
      this.playing = true;
      this.#follow();
    });
    this.#audio.addEventListener('pause', () => (this.playing = false));
    this.#audio.addEventListener('seeked', () => (this.position = this.#audio.currentTime));
    this.#audio.addEventListener('error', () => void this.#fallback(this.#id));
  }

  async open(id: string, length: number) {
    this.close();
    this.#id = id;
    this.duration = length;
    peaks(id, BARS).then(
      (bars) => this.#id === id && (this.bars = bars),
      () => {}, // no waveform; playback may still work
    );
    try {
      const url = await audioUrl(id);
      if (this.#id === id) this.#audio.src = url;
    } catch {
      if (this.#id === id) this.state = 'failed';
    }
  }

  close() {
    this.#id = '';
    this.#attempt = 0;
    this.#audio.pause();
    this.#audio.removeAttribute('src');
    this.#audio.load();
    if (this.#blob) URL.revokeObjectURL(this.#blob);
    this.#blob = '';
    this.#stopAt = null;
    this.#wantsPlay = false;
    this.#start = 0;
    this.position = this.duration = 0;
    this.state = 'ready';
    this.bars = [];
  }

  /** The web view does not know the format: try a WAV copy, then the same copy from memory (Linux). */
  async #fallback(id: string) {
    if (!id) return;
    this.#attempt += 1;
    if (this.#attempt > 2) {
      this.state = 'failed';
      return;
    }
    this.state = 'converting';
    try {
      let url = await convertedUrl(id);
      if (this.#attempt === 2) {
        const blob = await (await fetch(url)).blob();
        if (this.#id !== id) return;
        url = this.#blob = URL.createObjectURL(new Blob([blob], { type: 'audio/wav' }));
      }
      if (this.#id === id) this.#audio.src = url;
    } catch {
      if (this.#id === id) this.state = 'failed';
    }
  }

  play(from: number, until: number | null = null) {
    this.#stopAt = until;
    this.seek(from, false);
    this.#play();
  }

  toggle(until: number | null = null) {
    if (this.playing) return this.pause();
    this.#stopAt = until;
    this.#play();
  }

  pause() {
    this.#wantsPlay = false;
    this.#stopAt = null;
    this.#audio.pause();
  }

  seek(to: number, clearStop = true) {
    if (clearStop) this.#stopAt = null;
    this.position = this.#start = to;
    if (this.#audio.readyState >= 1) this.#audio.currentTime = to;
  }

  nextSpeed() {
    this.speed = SPEEDS[(SPEEDS.indexOf(this.speed) + 1) % SPEEDS.length];
    this.#audio.playbackRate = this.speed;
  }

  #play() {
    this.#wantsPlay = true;
    // Rejected when the source changes; the new source starts by itself.
    if (this.#audio.readyState >= 1) this.#audio.play().catch(() => {});
  }

  #follow() {
    cancelAnimationFrame(this.#frame);
    const step = () => {
      if (this.#audio.paused) return;
      if (!this.#audio.seeking) this.position = this.#audio.currentTime;
      if (this.#stopAt !== null && !this.#audio.seeking && this.position >= this.#stopAt) {
        // Stay inside the segment, so that it remains the current one.
        this.position = this.#start = this.#stopAt - 0.01;
        this.pause();
        return;
      }
      this.#frame = requestAnimationFrame(step);
    };
    step();
  }
}
