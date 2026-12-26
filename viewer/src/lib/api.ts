import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';

export interface Folder {
  path: string;
  name: string;
  children: Folder[];
  has_note: boolean;
}

export interface Item {
  id: string;
  dir: string;
  title: string;
  file: string;
  modified: number;
  ready: boolean;
  done: boolean;
  important: boolean;
  /** There is a text file, perhaps one without a Whisper result. */
  has_text: boolean;
  /** There are corrections by hand. */
  corrected: boolean;
  preview: string;
}

export interface Segment {
  key: string;
  start: number;
  end: number;
  original: string;
  ai: string | null;
  edited: string | null;
  unsure: boolean;
}

export interface Detail {
  id: string;
  done: boolean;
  important: boolean;
  segments: Segment[];
  text: string;
  compiled: string;
  cleaned: boolean;
  kompilat: Kompilat | null;
}

/** The text a language model wrote from all segments. */
export interface Kompilat {
  model: string;
  markdown: string;
  sections: { start: number; end: number; original: string; markdown: string; html: string }[];
  stale: boolean;
}

export type Kind = 'local' | 'anthropic' | 'openai' | 'mistral' | 'xai';

export interface Service {
  id: string;
  name: string;
  kind: Kind;
  url: string;
  model: string;
  private: boolean;
}

export interface Services {
  services: Service[];
  current: string | null;
}

export interface Progress {
  done: number;
  total: number;
  detail: Detail | null;
}

export interface Overview {
  folders: Folder[];
  items: Item[];
}

export interface SpeechModel {
  id: 'large' | 'turbo' | 'small';
  /** Download size in bytes. */
  size: number;
  /** It is on this computer. */
  here: boolean;
  /** How much longer it takes than the model of the trial, roughly. */
  cost: number;
}

export interface Hardware {
  cpu: string;
  /** In bytes. */
  ram: number;
  /** Memory of the largest graphics card, in bytes. 0 if there is none or nobody can tell. */
  vram: number;
  /** Graphics and processor share the memory. */
  unified: boolean;
}

/** How many seconds of sound one second is enough for, with the smallest model. */
export interface Speeds {
  /** Of the processor; on a Mac of everything together. */
  speed: number;
  /** Of the graphics card. `null` if there is no choice, 0 if it did not work. */
  graphics: number | null;
  /** Its name. */
  card: string | null;
}

export type Link = 'repo' | 'rphki' | 'customwebcode';

export const loadLibrary = () => invoke<Overview>('load_library');
export const addFolder = () => invoke<Overview | null>('add_folder');
export const removeFolder = (path: string) => invoke<Overview>('remove_folder', { path });
export const openItem = (id: string) => invoke<Detail>('open_item', { id });
export const saveText = (id: string, key: string, text: string | null) =>
  invoke<Detail>('save_text', { id, key, text });
export const setDone = (id: string, on: boolean) => invoke<Detail>('set_done', { id, on });
export const setImportant = (id: string, on: boolean) => invoke<Detail>('set_important', { id, on });
export const writeText = (id: string) => invoke<Detail>('write_text', { id });
export const search = (query: string) => invoke<string[]>('search', { query });
export const folderNote = (dir: string) => invoke<string | null>('folder_note', { dir });
export const peaks = (id: string, count: number) => invoke<number[]>('peaks', { id, count });
export const audioUrl = async (id: string) => convertFileSrc(await invoke<string>('audio_path', { id }));
export const convertedUrl = async (id: string) =>
  convertFileSrc(await invoke<string>('converted_audio', { id }));

export const aiServices = () => invoke<Services>('ai_services');
export const aiAddService = (kind: Kind, name: string, url: string, key: string) =>
  invoke<Services & { id: string; models: string[] }>('ai_add_service', { kind, name, url, key });
export const aiModels = (id: string) => invoke<string[]>('ai_models', { id });
export const aiSetModel = (id: string, model: string) => invoke<Services>('ai_set_model', { id, model });
export const aiUseService = (id: string) => invoke<Services>('ai_use_service', { id });
export const aiRemoveService = (id: string) => invoke<Services>('ai_remove_service', { id });
export const aiClean = (id: string, key: string | null, service: string, onprogress: (p: Progress) => void) =>
  invoke<Detail>('ai_clean', { id, key, service, progress: new Channel(onprogress) });
export const aiCompile = (id: string, service: string, onprogress: (p: Progress) => void) =>
  invoke<Detail>('ai_compile', { id, service, progress: new Channel(onprogress) });
export const aiCancel = (id: string) => invoke<void>('ai_cancel', { id });
export const aiUndo = (id: string, key: string | null) => invoke<Detail>('ai_undo', { id, key });
export const saveMarkdown = (id: string) => invoke<string | null>('save_markdown', { id });

export const convertModels = () => invoke<SpeechModel[]>('convert_models');
export const convertStart = (ids: string[], model: string, language: string | null, graphics: boolean, again: boolean) =>
  invoke<void>('convert_start', { ids, model, language, graphics, again });
export const convertStop = () => invoke<void>('convert_stop');
export const hardware = () => invoke<Hardware>('hardware');
export const trial = () => invoke<Speeds>('trial');
/** The last time the program crashed while the graphics card was working. */
export const graphicsCrashed = () => invoke<boolean>('graphics_crashed');
export const quit = () => invoke<void>('quit');

export const version = () => invoke<string>('version');
export const openLink = (link: Link) => invoke<void>('open_link', { link });
