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
  /** What the trial measured: seconds of sound per second. 0 before. */
  speed: number;
}

const NAME = 'view';

/** Elsewhere Whisper runs on the processor, and the best model would take ages on many computers. */
const model = navigator.userAgent.includes('Mac') ? 'large' : 'small';

export const standard: Prefs = { side: 236, list: 330, compare: false, model, language: 'auto', recursive: true, checked: false, speed: 0 };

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
