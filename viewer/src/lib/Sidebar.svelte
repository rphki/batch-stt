<script lang="ts" module>
  export type Scope = 'all' | 'open' | 'star' | { dir: string };
</script>

<script lang="ts">
  import type { Folder } from './api';
  import { convert } from './convert.svelte';
  import { formatNumber, t } from './i18n';

  interface Props {
    folders: Folder[];
    scope: Scope;
    count: (scope: Scope) => number;
    onpick: (scope: Scope) => void;
    onadd: () => void;
    onremove: (path: string) => void;
    /** What is shown instead of recordings. */
    page: 'setup' | 'convert' | 'check' | null;
    /** Recordings without a text. */
    waiting: number;
    /** Title of the recording being converted. */
    working: string;
    onsetup: () => void;
    oncheck: () => void;
    onconvert: () => void;
    onabout: () => void;
  }
  let { folders, scope, count, onpick, onadd, onremove, page, waiting, working, onsetup, oncheck, onconvert, onabout }: Props = $props();
  let closed = $state<Record<string, boolean>>({});
  const smart = ['all', 'open', 'star'] as const;
  const chosen = (s: Scope) => !page && scope === s;
  const selected = (dir: string) => !page && typeof scope === 'object' && scope.dir === dir;
</script>

{#snippet branch(folder: Folder, depth: number)}
  <li>
    <div class={['row', { on: selected(folder.path) }]} style:padding-left="{depth * 14}px">
      {#if folder.children.length}
        <button
          class="twist"
          aria-expanded={!closed[folder.path]}
          aria-label={t(closed[folder.path] ? 'expand' : 'collapse', { name: folder.name })}
          onclick={() => (closed[folder.path] = !closed[folder.path])}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M3 1l4 4-4 4" /></svg>
        </button>
      {:else}
        <span class="twist"></span>
      {/if}
      <button class="pick" title={folder.path} aria-pressed={selected(folder.path)} onclick={() => onpick({ dir: folder.path })}>
        <svg class="folder" width="16" height="14" viewBox="0 0 16 14" aria-hidden="true">
          <path d="M1 3a1.500 1.500 0 0 1 1.500-1.500H6l1.500 2h6A1.500 1.500 0 0 1 15 5v6.500a1.500 1.500 0 0 1-1.500 1.500h-11A1.500 1.500 0 0 1 1 11.500z" />
        </svg>
        <span class="name">{folder.name}</span>
        <span class="count">{formatNumber(count({ dir: folder.path }))}</span>
      </button>
      {#if depth === 0}
        <button class="remove" aria-label={t('removeFolder', { name: folder.name })} title={t('removeFolder', { name: folder.name })} onclick={() => onremove(folder.path)}>×</button>
      {/if}
    </div>
    {#if folder.children.length && !closed[folder.path]}
      <ul>
        {#each folder.children as child (child.path)}
          {@render branch(child, depth + 1)}
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

<nav aria-label={t('folders')}>
  <ul>
    {#each smart as s (s)}
      <li class={['row', { on: chosen(s) }]}>
        <button class="pick" aria-pressed={chosen(s)} onclick={() => onpick(s)}>
          <span class="name">{t(s)}</span><span class="count">{formatNumber(count(s))}</span>
        </button>
      </li>
    {/each}
  </ul>
  <div class="tree">
    <h2>{t('folders')}</h2>
    <ul>
      {#each folders as folder (folder.path)}
        {@render branch(folder, 0)}
      {/each}
    </ul>
  </div>
  {#if convert.models.length}
    <button class={['card', { on: page === 'convert' }]} aria-pressed={page === 'convert'} onclick={onconvert}>
      <span class="top">
        <b>{t('convert')}</b>
        {#if convert.running}<span>{t('convertCardCount', { n: formatNumber(convert.finished + 1), total: formatNumber(convert.queue.length) })}</span>{/if}
      </span>
      {#if convert.running}<span class="bar"><span style:width="{(convert.download ?? convert.total) * 100}%"></span></span>{/if}
      <small>
        {#if convert.download !== null}{t('convertDownloading', { n: Math.round(convert.download * 100) })}
        {:else if convert.running}{working}
        {:else if !waiting}{t('convertNothing')}
        {:else}{waiting === 1 ? t('convertCardOne') : t('convertCardMany', { n: formatNumber(waiting) })}{/if}
      </small>
    </button>
  {/if}
  <div>
    <div class={['row', { on: page === 'setup' }]}>
      <button class="pick" aria-pressed={page === 'setup'} onclick={onsetup}>{t('aiSetup')}</button>
    </div>
    <div class={['row', { on: page === 'check' }]}>
      <button class="pick" aria-pressed={page === 'check'} onclick={oncheck}>{t('check')}</button>
    </div>
    <div class="row"><button class="pick" onclick={onabout}>{t('about')}</button></div>
  </div>
  <button class="button add" onclick={onadd}>{t('addFolder')}</button>
</nav>

<style>
  nav { display: flex; flex-direction: column; gap: 18px; padding: 16px 12px 12px; background: var(--side); border-right: 1px solid var(--line); min-height: 0; }
  ul { margin: 0; padding: 0; list-style: none; }
  h2 { margin: 0; padding: 0 10px 4px; font-size: 12px; font-weight: 600; color: var(--mute); }
  .tree { flex: 1; min-height: 0; overflow: auto; }
  .card { display: flex; flex-direction: column; gap: 8px; padding: 12px; border: 1px solid var(--line); border-radius: 10px; background: var(--pane); text-align: left; }
  .card.on { border-color: var(--accent); }
  .top { display: flex; justify-content: space-between; gap: 8px; }
  .top span { color: var(--mute); font-variant-numeric: tabular-nums; }
  .bar { height: 4px; border-radius: 2px; background: var(--selected); overflow: hidden; }
  .bar span { display: block; height: 4px; background: var(--accent); }
  small { font-size: 12px; color: var(--mute); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .row { position: relative; display: flex; align-items: center; border-radius: 7px; }
  .row:hover { background: var(--hover); }
  .row.on { background: var(--selected); font-weight: 600; }
  .row button { border: 0; background: transparent; }
  .pick { flex: 1; min-width: 0; display: flex; align-items: center; gap: 7px; min-height: 32px; padding: 0 10px; text-align: left; font-weight: inherit; }
  .tree .pick { padding-left: 2px; }
  .name { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  /* No gap to the row above. */
  .add { margin-top: -18px; }
  .count { font-size: 12px; font-weight: 400; color: var(--mute); font-variant-numeric: tabular-nums; }
  .twist { flex: none; width: 22px; height: 32px; padding: 0; color: var(--mute); }
  .twist[aria-expanded='true'] svg { transform: rotate(90deg); }
  svg path { fill: none; stroke: currentColor; stroke-width: 1.5; }
  .folder { flex: none; color: var(--accent); }
  .remove { position: absolute; right: 2px; width: 26px; height: 32px; padding: 0; color: var(--mute); font-size: 16px; opacity: 0; }
  .row:hover .remove, .remove:focus-visible { opacity: 1; }
  .row:has(.remove):hover .count, .row:has(.remove:focus-visible) .count { visibility: hidden; }
</style>
