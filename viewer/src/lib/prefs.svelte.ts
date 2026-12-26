export interface Prefs {
  /** Width of the folder column, in pixels. */
  side: number;
  /** Width of the list, in pixels. */
  list: number;
  /** Shows the original next to the compiled text. */
  compare: boolean;
  /** Speech model for converting. */
  model: string;
  /** Spoken language, or `auto`. */
  language: string;
  /** Convert subfolders too. */
  recursive: boolean;
  /** The first look at what this computer can do is over. */
  checked: boolean;
  /** What the trial measured, see `Speeds`: seconds of sound per second. 0 before. */
  speed: number;
  /** The same for the graphics card. `null` if unknown, 0 if it does not work. */
  graphics: number | null;
  card: string | null;
  /** Never use the graphics card, for trouble with drivers. */
  processor: boolean;
}

const NAME = 'view';

/** Elsewhere Whisper runs on the processor, and the best model would take ages on many computers. */
const model = navigator.userAgent.includes('Mac') ? 'large' : 'small';

export const standard: Prefs = { side: 236, list: 330, compare: false, model, language: 'auto', recursive: true, checked: false, speed: 0, graphics: null, card: null, processor: false };

function load(): Prefs {
  try {
    return { ...standard, ...JSON.parse(localStorage.getItem(NAME) ?? '{}') };
  } catch {
    return { ...standard };
  }
}

/** How the person has arranged the window and wants to convert. */
export const prefs = $state(load());

/** Remembers it for the next start. */
export function keep() {
  try {
    localStorage.setItem(NAME, JSON.stringify(prefs));
  } catch {
    // Then it lasts until the window is closed.
  }
}

/** Whether to use the graphics card: if it is faster, or if nobody has tried yet. */
export const useGraphics = () => !prefs.processor && (prefs.graphics === null || prefs.graphics > prefs.speed);
