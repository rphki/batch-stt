<script lang="ts">
  import { keep, prefs, standard } from './prefs.svelte';

  interface Props {
    column: 'side' | 'list';
    label: string;
    /** Where the line is, in pixels from the left. */
    at: number;
    width: number;
    min: number;
    max: number;
  }
  let { column, label, at, width, min, max }: Props = $props();
  const STEP = 16;
  /** Pointer position and width when dragging began. */
  let from = $state.raw<{ x: number; width: number } | null>(null);

  const set = (to: number) => (prefs[column] = Math.round(Math.max(min, Math.min(max, to))));

  function down(e: PointerEvent & { currentTarget: HTMLElement }) {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    from = { x: e.clientX, width };
  }

  function drop() {
    if (!from) return;
    from = null;
    keep();
  }

  function keys(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    set(width + (e.key === 'ArrowLeft' ? -STEP : STEP));
    keep();
  }

  function reset() {
    prefs[column] = standard[column];
    keep();
  }
</script>

<!-- A separator that can be moved is a control. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={{ dragging: from }}
  role="separator"
  aria-orientation="vertical"
  aria-label={label}
  aria-valuenow={width}
  aria-valuemin={min}
  aria-valuemax={max}
  tabindex="0"
  style:left="{at}px"
  onpointerdown={down}
  onpointermove={(e) => from && set(from.width + e.clientX - from.x)}
  onpointerup={drop}
  onpointercancel={drop}
  onkeydown={keys}
  ondblclick={reset}
></div>

<style>
  div { position: absolute; top: 0; bottom: 0; z-index: 2; width: 9px; margin-left: -5px; cursor: col-resize; touch-action: none; }
  div::after { content: ''; position: absolute; top: 0; bottom: 0; left: 3px; width: 3px; background: var(--accent); opacity: 0; }
  div:hover::after, div.dragging::after, div:focus-visible::after { opacity: 1; }
  div:focus-visible { outline: none; }
</style>
