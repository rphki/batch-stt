export interface Prefs {
  /** Width of the folder column, in pixels. */
  side: number;
  /** Width of the list, in pixels. */
  list: number;
  /** Shows the original next to the compiled text. */
  compare: boolean;
}

const NAME = 'view';

export const standard: Prefs = { side: 236, list: 330, compare: false };

function load(): Prefs {
  try {
    return { ...standard, ...JSON.parse(localStorage.getItem(NAME) ?? '{}') };
  } catch {
    return { ...standard };
  }
}

/** How the person has arranged the window. */
export const prefs = $state(load());

/** Remembers the arrangement for the next start. */
export function keep() {
  try {
    localStorage.setItem(NAME, JSON.stringify(prefs));
  } catch {
    // Then it lasts until the window is closed.
  }
}
