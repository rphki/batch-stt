import { listen } from '@tauri-apps/api/event';
import * as api from './api';
import type { Item, SpeechModel } from './api';
import { t } from './i18n';
import { prefs, useGraphics } from './prefs.svelte';

export interface Entry {
  id: string;
  state: 'waiting' | 'active' | 'done' | 'failed';
  /** Why it failed. */
  reason?: string;
}

type Event =
  | { kind: 'download'; model: string; done: number }
  | { kind: 'begin' | 'skipped'; id: string }
  | { kind: 'loaded'; graphics: string | null }
  | { kind: 'progress'; id: string; done: number; text: string }
  | { kind: 'done'; id: string; item: Item }
  | { kind: 'failed'; id: string; name: string; message: string }
  | { kind: 'end'; name: string | null; message: string };

const reasons = {
  loop: 'convertLoop',
  format: navigator.userAgent.includes('Linux') ? 'convertFormatLinux' : 'convertFormat',
  unsupported: 'convertUnsupported',
  noSpeechModel: 'convertNoModel',
  download: 'convertDownloadFailed',
} as const;

export const explain = (name: string, message: string) =>
  t(name in reasons ? reasons[name as keyof typeof reasons] : 'error', { message });

/** How much of the latest text is shown. */
const LIVE = 220;

/** The recordings being converted. Lives as long as the window. */
class Convert {
  models = $state.raw<SpeechModel[]>([]);
  /** This run: finished, current and waiting recordings, in order. */
  queue = $state.raw<Entry[]>([]);
  running = $state(false);
  stopping = $state(false);
  /** Of the current recording, from 0 to 1. */
  progress = $state(0);
  live = $state('');
  /** The graphics card in use, `null` for the processor. Unknown before, and on Macs. */
  graphics = $state<string | null>();
  /** From 0 to 1 while a model is being downloaded. */
  download = $state<number | null>(null);

  finished = $derived(this.queue.filter((e) => e.state === 'done' || e.state === 'failed').length);
  failed = $derived(this.queue.filter((e) => e.state === 'failed').length);
  total = $derived(this.queue.length ? (this.finished + this.progress) / this.queue.length : 0);
  active = $derived(this.queue.find((e) => e.state === 'active'));
  #states = $derived(new Map(this.queue.map((e) => [e.id, e])));

  get model() {
    return this.models.find((m) => m.id === prefs.model) ?? this.models[0];
  }

  entry(id: string): Entry | undefined {
    return this.#states.get(id);
  }

  /** Waiting or being worked on. */
  busy(id: string): boolean {
    const state = this.entry(id)?.state;
    return state === 'waiting' || state === 'active';
  }

  async load() {
    this.models = await api.convertModels();
  }

  /** `onitem` hears of every new text, `onerror` of trouble that ends a run. */
  watch(onitem: (item: Item) => void, onerror: (message: string) => void) {
    return listen<Event>('convert', ({ payload: e }) => {
      switch (e.kind) {
        case 'download': {
          const size = this.models.find((m) => m.id === e.model)?.size ?? 1;
          this.download = Math.min(1, e.done / size);
          break;
        }
        case 'begin':
          if (this.download !== null) void this.load();
          this.download = null;
          this.progress = 0;
          this.live = '';
          this.#set(e.id, { state: 'active' });
          break;
        case 'loaded':
          this.graphics = e.graphics;
          break;
        case 'progress':
          this.progress = e.done;
          if (e.text) this.live = `${this.live} ${e.text}`.slice(-LIVE).trim();
          break;
        case 'done':
          this.progress = 0;
          this.#set(e.id, { state: 'done' });
          onitem(e.item);
          break;
        case 'skipped':
          this.queue = this.queue.filter((x) => x.id !== e.id);
          break;
        case 'failed':
          this.progress = 0;
          this.#set(e.id, { state: 'failed', reason: explain(e.name, e.message) });
          break;
        case 'end':
          this.running = this.stopping = false;
          this.download = null;
          this.progress = 0;
          // What did not get its turn is simply still to be done.
          this.queue = this.queue.filter((x) => x.state === 'done' || x.state === 'failed');
          void this.load();
          if (e.name && e.name !== 'cancelled') onerror(explain(e.name, e.message));
      }
    });
  }

  #set(id: string, change: Omit<Entry, 'id'>) {
    this.queue = this.queue.map((e) => (e.id === id ? { id, ...change } : e));
  }

  async start(ids: string[], again = false) {
    const fresh = ids.filter((id) => !this.busy(id));
    if (!fresh.length || !this.model || this.stopping) return;
    const before = this.queue;
    const kept = this.running ? before.filter((e) => !fresh.includes(e.id)) : [];
    this.queue = [...kept, ...fresh.map((id): Entry => ({ id, state: 'waiting' }))];
    this.running = true;
    if (!kept.length) this.graphics = undefined;
    try {
      await api.convertStart(fresh, this.model.id, prefs.language === 'auto' ? null : prefs.language, useGraphics(), again);
    } catch (e) {
      this.queue = before;
      this.running = kept.length > 0;
      throw e;
    }
  }

  async stop() {
    this.stopping = true;
    await api.convertStop();
  }
}

export const convert = new Convert();
