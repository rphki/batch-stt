<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import About from './lib/About.svelte';
  import { ai, describe } from './lib/ai.svelte';
  import * as api from './lib/api';
  import type { Detail, Folder, Item, Overview } from './lib/api';
  import CheckPage from './lib/CheckPage.svelte';
  import { convert } from './lib/convert.svelte';
  import ConvertPage from './lib/ConvertPage.svelte';
  import Divider from './lib/Divider.svelte';
  import { t } from './lib/i18n';
  import ItemList from './lib/ItemList.svelte';
  import { keep, prefs } from './lib/prefs.svelte';
  import Reader from './lib/Reader.svelte';
  import Services from './lib/Services.svelte';
  import Sidebar, { type Scope } from './lib/Sidebar.svelte';

  const RESCAN_AFTER = 5000;
  /** Narrowest columns, in pixels. */
  const [SIDE, LIST, TEXT] = [170, 220, 420];

  let folders = $state.raw<Folder[]>([]);
  let items = $state.raw<Item[]>([]);
  let loaded = $state(false);
  let scope = $state.raw<Scope>('all');
  let query = $state('');
  let hits = $state.raw<Set<string> | null>(null);
  let onlyStar = $state(false);
  let current = $state<string | null>(null);
  let detail = $state.raw<Detail | null>(null);
  let note = $state.raw<{ dir: string; html: string } | null>(null);
  let showNote = $state(false);
  /** Shown instead of recordings. */
  let page = $state<'setup' | 'convert' | 'check' | null>(null);
  /** Folder to convert; empty for all. */
  let convertDir = $state('');
  let about = $state(false);
  let closing = $state(false);
  let error = $state('');
  let scanned = 0;

  // The text always keeps its share, also in a window that has become smaller.
  let room = $state(window.innerWidth);
  let sideMax = $derived(Math.max(SIDE, room - LIST - TEXT));
  let side = $derived(Math.max(SIDE, Math.min(prefs.side, sideMax)));
  let listMax = $derived(Math.max(LIST, room - side - TEXT));
  let list = $derived(Math.max(LIST, Math.min(prefs.list, listMax)));

  const within = (dir: string, parent: string) =>
    dir === parent || (dir.startsWith(parent) && '/\\'.includes(dir[parent.length]));

  function matches(item: Item, scope: Scope): boolean {
    if (scope === 'all') return true;
    if (scope === 'open') return item.ready && !item.done;
    if (scope === 'star') return item.important;
    return within(item.dir, scope.dir);
  }

  let counts = $derived.by(() => {
    // Read here, not only in the returned function, so that a change to the items starts a fresh cache.
    const all = items;
    const known = new Map<string, number>();
    return (scope: Scope) => {
      const key = typeof scope === 'object' ? `/${scope.dir}` : scope;
      if (!known.has(key)) known.set(key, all.filter((i) => matches(i, scope)).length);
      return known.get(key)!;
    };
  });
  let shown = $derived(
    items.filter((i) => (hits ? hits.has(i.id) : matches(i, scope)) && (!onlyStar || i.important)),
  );
  let folder = $derived(typeof scope === 'object' ? find(folders, scope.dir) : undefined);
  let title = $derived(hits ? t('searchTitle') : typeof scope === 'string' ? t(scope) : (folder?.name ?? ''));
  let item = $derived(items.find((i) => i.id === current));

  function find(list: Folder[], path: string): Folder | undefined {
    for (const f of list) {
      const found = f.path === path ? f : find(f.children, path);
      if (found) return found;
    }
  }

  const fail = (e: unknown) => (error = describe(e));

  function take(overview: Overview) {
    ({ folders, items } = overview);
    scanned = Date.now();
    loaded = true;
    if (typeof scope === 'object' && !find(folders, scope.dir)) scope = 'all';
    if (convertDir && !find(folders, convertDir)) convertDir = '';
    if (current && !items.some((i) => i.id === current)) current = detail = null;
  }

  async function rescan() {
    try {
      take(await api.loadLibrary());
    } catch (e) {
      fail(e);
    }
  }

  onMount(() => {
    void rescan();
    ai.load().catch(fail);
    convert.load().catch(fail);
    api.graphicsCrashed().then((crashed) => {
      if (!crashed) return;
      prefs.graphics = 0;
      keep();
      error = t('graphicsCrashed');
    }, fail);
    const listening = [
      convert.watch(converted, (message) => (error = message)),
      listen('about', () => (about = true)),
      listen('closing', () => (closing = true)),
    ];
    // Files may have changed while another program was in front.
    const focus = () => Date.now() - scanned > RESCAN_AFTER && void rescan();
    window.addEventListener('focus', focus);
    return () => {
      window.removeEventListener('focus', focus);
      listening.forEach((l) => void l.then((stop) => stop()));
    };
  });

  $effect(() => {
    const text = query.trim();
    if (!text) {
      hits = null;
      return;
    }
    const timer = setTimeout(async () => {
      try {
        const found = new Set(await api.search(text));
        if (query.trim() === text) hits = found;
      } catch (e) {
        fail(e);
      }
    }, 150);
    return () => clearTimeout(timer);
  });

  async function open(id: string) {
    showNote = false;
    page = null;
    if (id === current) return;
    try {
      const next = await api.openItem(id);
      current = id;
      detail = next;
      error = '';
    } catch (e) {
      fail(e);
    }
  }

  async function pick(next: Scope) {
    scope = next;
    query = '';
    showNote = false;
    page = null;
    note = null;
    if (typeof next !== 'object' || !find(folders, next.dir)?.has_note) return;
    try {
      const html = await api.folderNote(next.dir);
      if (html && scope === next) {
        note = { dir: next.dir, html };
        showNote = true;
      }
    } catch (e) {
      fail(e);
    }
  }

  function changed(next: Detail) {
    error = '';
    // An answer can arrive after another recording was opened.
    if (next.id === current) detail = next;
    items = items.map((i) => (i.id === next.id ? { ...i, done: next.done, important: next.important } : i));
  }

  /** A recording has got its text. */
  async function converted(item: Item) {
    items = items.map((i) => (i.id === item.id ? item : i));
    if (item.id !== current) return;
    try {
      changed(await api.openItem(item.id));
    } catch (e) {
      fail(e);
    }
  }

  function openConvert() {
    // Starts with the folder being looked at.
    if (page !== 'convert' && !convert.running) convertDir = typeof scope === 'object' ? scope.dir : '';
    page = 'convert';
  }

  async function convertOne(id: string) {
    const item = items.find((i) => i.id === id);
    // The model has to be downloaded first: that is asked and shown over there.
    if (!item || !convert.model?.here) {
      convertDir = item?.dir ?? '';
      page = 'convert';
      return;
    }
    await convert.start([id], item.has_text).catch(fail);
  }

  async function add() {
    try {
      const overview = await api.addFolder();
      if (overview) take(overview);
    } catch (e) {
      fail(e);
    }
  }

  async function remove(path: string) {
    try {
      take(await api.removeFolder(path));
    } catch (e) {
      fail(e);
    }
  }
</script>

<svelte:window bind:innerWidth={room} />

{#if loaded && !folders.length && !prefs.checked}
  <main class="first"><CheckPage onerror={fail} onnext={() => { prefs.checked = true; keep(); }} /></main>
{:else if loaded && !folders.length}
  <main class="welcome">
    <h1>{t('welcome')}</h1>
    <p>{t('welcomeText')}</p>
    <button class="button primary" onclick={add}>{t('addFolder')}</button>
  </main>
{:else if loaded}
  <div class="window" style:grid-template-columns="{side}px {list}px minmax(0, 1fr)">
    <Sidebar {folders} {scope} count={counts} onpick={pick} onadd={add} onremove={remove} {page}
      waiting={items.filter((i) => !i.ready && !i.has_text).length}
      working={items.find((i) => i.id === convert.active?.id)?.title ?? ''}
      onsetup={() => (page = 'setup')} oncheck={() => (page = 'check')} onconvert={openConvert} onabout={() => (about = true)} />
    {#if page === 'setup'}
      <main class="wide"><Services onerror={fail} /></main>
    {:else if page === 'check'}
      <main class="wide"><CheckPage onerror={fail} onsetup={() => (page = 'setup')} /></main>
    {:else if page === 'convert'}
      <main class="wide"><ConvertPage {folders} {items} bind:dir={convertDir} onadd={add} onopen={open} onerror={fail} /></main>
    {:else}
    <ItemList {title} items={shown} {current} bind:query bind:onlyStar hasNote={!!note && !hits} bind:showNote onpick={open} onconvert={convertOne} />
    <main>
      {#if showNote && note}
        <!-- Reduced to harmless markup by the Rust side. -->
        <article>{@html note.html}</article>
      {:else if item && detail}
        {#key detail.id}
          <Reader {item} {detail} onchange={changed} onerror={fail} onsetup={() => (page = 'setup')} onconvert={convertOne} />
        {/key}
      {:else}
        <p class="hint">{t('pick')}</p>
      {/if}
    </main>
    <Divider column="list" label={t('widthList')} at={side + list} width={list} min={LIST} max={listMax} />
    {/if}
    <Divider column="side" label={t('widthSide')} at={side} width={side} min={SIDE} max={sideMax} />
  </div>
{/if}
{#if about}<About onclose={() => (about = false)} onerror={fail} />{/if}
{#if closing && convert.running}
  <div class="error" role="alert">
    {t('convertClose')}
    <button class="button small" onclick={() => api.quit().catch(fail)}>{t('convertQuit')}</button>
    <button class="button small primary" onclick={() => (closing = false)}>{t('convertGoOn')}</button>
  </div>
{:else if error}
  <div class="error" role="alert">{error}<button class="button small" onclick={() => (error = '')}>{t('close')}</button></div>
{/if}

<style>
  .window { position: relative; display: grid; grid-template-rows: minmax(0, 1fr); height: 100vh; user-select: none; -webkit-user-select: none; }
  main { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .wide { grid-column: 2 / -1; }
  .first { height: 100vh; }
  .welcome { height: 100vh; align-items: center; justify-content: center; text-align: center; }
  .welcome h1 { margin: 0; font-size: 24px; }
  .welcome p { margin: 6px 0 20px; color: var(--mute); }
  article { max-width: 720px; padding: 24px 40px; overflow: auto; font-size: 16px; line-height: 1.55; user-select: text; -webkit-user-select: text; }
  .hint { margin: auto; color: var(--mute); }
  .error { position: fixed; right: 20px; bottom: 84px; display: flex; align-items: center; gap: 14px; max-width: 560px; padding: 12px 14px; border: 1px solid var(--accent); border-radius: 10px; background: var(--wash); overflow-wrap: anywhere; }
</style>
