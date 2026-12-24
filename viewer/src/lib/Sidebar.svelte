<script lang="ts" module>
  export type Scope = 'all' | 'open' | 'star' | { dir: string };
</script>

<script lang="ts">
  import type { Folder } from './api';
  import { formatNumber, t } from './i18n';

  interface Props {
    folders: Folder[];
    scope: Scope;
    count: (scope: Scope) => number;
    onpick: (scope: Scope) => void;
    onadd: () => void;
    onremove: (path: string) => void;
    setup: boolean;
    onsetup: () => void;
  }
  let { folders, scope, count, onpick, onadd, onremove, setup, onsetup }: Props = $props();
  let closed = $state<Record<string, boolean>>({});
  const smart = ['all', 'open', 'star'] as const;
  const chosen = (s: Scope) => !setup && scope === s;
  const selected = (dir: string) => !setup && typeof scope === 'object' && scope.dir === dir;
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
  <div class={['row', { on: setup }]}>
    <button class="pick" aria-pressed={setup} onclick={onsetup}>{t('aiSetup')}</button>
  </div>
  <button class="button" onclick={onadd}>{t('addFolder')}</button>
</nav>

<style>
  nav { display: flex; flex-direction: column; gap: 18px; padding: 16px 12px 12px; background: var(--side); border-right: 1px solid var(--line); min-height: 0; }
  ul { margin: 0; padding: 0; list-style: none; }
  h2 { margin: 0; padding: 0 10px 4px; font-size: 12px; font-weight: 600; color: var(--mute); }
  .tree { flex: 1; min-height: 0; overflow: auto; }
  .row { position: relative; display: flex; align-items: center; border-radius: 7px; }
  .row:hover { background: var(--hover); }
  .row.on { background: var(--selected); font-weight: 600; }
  .row button { border: 0; background: transparent; }
  .pick { flex: 1; min-width: 0; display: flex; align-items: center; gap: 7px; min-height: 32px; padding: 0 10px; text-align: left; font-weight: inherit; }
  .tree .pick { padding-left: 2px; }
  .name { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .count { font-size: 12px; font-weight: 400; color: var(--mute); font-variant-numeric: tabular-nums; }
  .twist { flex: none; width: 22px; height: 32px; padding: 0; color: var(--mute); }
  .twist[aria-expanded='true'] svg { transform: rotate(90deg); }
  svg path { fill: none; stroke: currentColor; stroke-width: 1.5; }
  .folder { flex: none; color: var(--accent); }
  .remove { position: absolute; right: 2px; width: 26px; height: 32px; padding: 0; color: var(--mute); font-size: 16px; opacity: 0; }
  .row:hover .remove, .remove:focus-visible { opacity: 1; }
  .row:has(.remove):hover .count, .row:has(.remove:focus-visible) .count { visibility: hidden; }
</style>
