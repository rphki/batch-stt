<script lang="ts">
  import type { Item } from './api';
  import { convert } from './convert.svelte';
  import Icon from './Icon.svelte';
  import { formatDate, formatNumber, t } from './i18n';

  interface Props {
    title: string;
    items: Item[];
    current: string | null;
    query: string;
    onlyStar: boolean;
    hasNote: boolean;
    showNote: boolean;
    onpick: (id: string) => void;
    onconvert: (id: string) => void;
  }
  let { title, items, current, query = $bindable(), onlyStar = $bindable(), hasNote, showNote = $bindable(), onpick, onconvert }: Props = $props();

  // Archives hold thousands of recordings: only the visible rows exist.
  const ROW = 96;
  const EXTRA = 6;
  let top = $state(0);
  let height = $state(600);
  let scroller: HTMLElement;
  let first = $derived(Math.max(0, Math.floor(top / ROW) - EXTRA));
  let visible = $derived(items.slice(first, Math.ceil((top + height) / ROW) + EXTRA));

  let shown = '';
  $effect(() => {
    if (title !== shown) {
      shown = title;
      scroller.scrollTop = 0;
    }
  });
</script>

<section aria-label={title}>
  <header>
    <div class="title">
      <h2>{title}</h2>
      <span>{items.length === 1 ? t('oneItem') : t('items', { n: formatNumber(items.length) })}</span>
    </div>
    <input type="search" placeholder={t('search')} aria-label={t('search')} bind:value={query} />
    <div class="filters">
      <button class="button small" aria-pressed={onlyStar} onclick={() => (onlyStar = !onlyStar)}>{t('onlyStar')}</button>
      {#if hasNote}
        <button class="button small" aria-pressed={showNote} onclick={() => (showNote = !showNote)}>{t('note')}</button>
      {/if}
    </div>
  </header>
  <div class="scroll" bind:this={scroller} bind:clientHeight={height} onscroll={() => (top = scroller.scrollTop)}>
    <div style:height="{items.length * ROW}px" style:padding-top="{first * ROW}px">
      {#each visible as item (item.id)}
        <div class={['row', { on: item.id === current }]} style:height="{ROW}px">
          <button class="item" aria-pressed={item.id === current} onclick={() => onpick(item.id)}>
            <span class={['dot', { open: item.ready && !item.done }]}></span>
            <span class="name"><b>{item.title}</b>{#if item.important}<Icon name="star" label={t('star')} />{/if}</span>
            <span class="date">{formatDate(item.modified)}</span>
            <span class="preview">
              {#if convert.active?.id === item.id}{t('nowConverting', { n: Math.round(convert.progress * 100) })}
              {:else if convert.busy(item.id)}{t('convertWaits')}
              {:else}{item.ready ? item.preview : t('notReady')}{/if}
            </span>
          </button>
          <!-- With a text file in the way, the reader asks first. -->
          {#if !item.ready && !item.has_text && !convert.busy(item.id) && convert.models.length}
            <button class="button small go" disabled={convert.stopping} aria-label={t('convertItem', { name: item.title })} onclick={() => onconvert(item.id)}>{t('convert')}</button>
          {/if}
        </div>
      {/each}
    </div>
    {#if !items.length}<p>{t('nothing')}</p>{/if}
  </div>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; background: var(--pane); border-right: 1px solid var(--line); }
  header { display: flex; flex-direction: column; gap: 10px; padding: 16px 16px 12px; border-bottom: 1px solid var(--line); }
  .title { display: flex; align-items: baseline; gap: 8px; }
  h2 { flex: 1; min-width: 0; margin: 0; font-size: 16px; font-weight: 650; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .title span { flex: none; font-size: 12px; color: var(--mute); }
  input { height: 34px; padding: 0 12px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); }
  .filters { display: flex; gap: 8px; }
  .scroll { flex: 1; min-height: 0; overflow: auto; }
  p { margin: 0; padding: 20px 18px; color: var(--mute); }
  .item { display: grid; grid-template-columns: 8px minmax(0, 1fr); grid-template-rows: auto auto 1fr; column-gap: 8px; width: 100%; height: 100%; padding: 11px 16px 8px 10px; border: 0; background: transparent; text-align: left; overflow: hidden; }
  .row { position: relative; border-bottom: 1px solid var(--line); }
  .row:hover { background: var(--hover); }
  .row.on { background: var(--wash); }
  .go { position: absolute; right: 14px; bottom: 12px; }
  .item > :not(.dot) { grid-column: 2; }
  .dot { grid-row: 1; width: 8px; height: 8px; margin-top: 6px; border-radius: 50%; }
  .dot.open { background: var(--accent); }
  .name { display: flex; align-items: center; gap: 8px; color: var(--accent); }
  .name b { flex: 1; color: var(--ink); font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .date { font-size: 12px; color: var(--mute); }
  .preview { font-size: 13px; line-height: 1.35; color: var(--mute); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; align-self: start; }
</style>
