import * as api from './api';
import type { Detail, Service, Services } from './api';
import { t } from './i18n';

export interface Job {
  kind: 'clean' | 'one' | 'compile';
  /** The segment, for `one`. */
  key?: string;
  /** From 0 to 1. */
  progress: number;
}

/** Services and running jobs. Lives as long as the window, so a job goes on when another recording is opened. */
class Ai {
  services = $state.raw<Service[]>([]);
  current = $state.raw<string | null>(null);
  jobs = $state<Record<string, Job>>({});
  service = $derived(this.services.find((s) => s.id === this.current));

  take({ services, current }: Services) {
    this.services = services;
    this.current = current;
  }

  async load() {
    this.take(await api.aiServices());
  }

  async use(id: string) {
    this.take(await api.aiUseService(id));
  }

  /** Resolves to the recording as it is afterwards, or to nothing if the job was cancelled. */
  async run(id: string, job: Omit<Job, 'progress'>, onchange: (detail: Detail) => void): Promise<Detail | undefined> {
    const service = this.current;
    if (!service || this.jobs[id]) return;
    this.jobs[id] = { ...job, progress: 0 };
    const report = ({ done, total, detail }: api.Progress) => {
      if (this.jobs[id]) this.jobs[id].progress = done / total;
      if (detail) onchange(detail);
    };
    try {
      const detail = await (job.kind === 'compile'
        ? api.aiCompile(id, service, report)
        : api.aiClean(id, job.key ?? null, service, report));
      onchange(detail);
      return detail;
    } catch (e) {
      if (!(isFailure(e) && e.name === 'cancelled')) throw e;
    } finally {
      delete this.jobs[id];
    }
  }
}

export const ai = new Ai();

interface Failure {
  name: string;
  message: string;
}

const isFailure = (e: unknown): e is Failure =>
  typeof e === 'object' && e !== null && 'name' in e && 'message' in e && !(e instanceof Error);

const messages = {
  address: 'aiAddress',
  unreachable: 'aiUnreachable',
  key: 'aiKey',
  noModelServer: 'aiNoModelServer',
  noModels: 'aiNoModels',
  noModel: 'aiNoModel',
  cutOff: 'aiCutOff',
  refused: 'aiRefused',
  unusable: 'aiUnusable',
  keychain: 'aiKeychain',
} as const;

/** What went wrong, in the person's language where the reason is known. */
export function describe(e: unknown): string {
  if (isFailure(e) && e.name in messages) return t(messages[e.name as keyof typeof messages], { message: e.message });
  const message = isFailure(e) || e instanceof Error ? e.message : String(e);
  return t('error', { message });
}

export interface Word {
  text: string;
  changed: boolean;
}

/** Marks the words that differ between two texts. */
export function compare(before: string, after: string): [Word[], Word[]] {
  const words = (s: string): string[] => s.match(/\S+\s*/g) ?? [];
  const [a, b] = [words(before), words(after)];
  const same = (i: number, j: number) => a[i].trim() === b[j].trim();
  // Length of the longest common run of words from i and j on.
  const common = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      common[i][j] = same(i, j) ? common[i + 1][j + 1] + 1 : Math.max(common[i + 1][j], common[i][j + 1]);
    }
  }
  const [left, right] = [a, b].map((list) => list.map((text) => ({ text, changed: true })));
  for (let i = 0, j = 0; i < a.length && j < b.length; ) {
    if (same(i, j)) left[i++].changed = right[j++].changed = false;
    else if (common[i + 1][j] >= common[i][j + 1]) i++;
    else j++;
  }
  return [left, right];
}
