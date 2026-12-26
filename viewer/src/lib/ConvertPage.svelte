<script lang="ts">
  import type { Folder, Item } from './api';
  import { convert, type Entry } from './convert.svelte';
  import { formatNumber, formatSize, t } from './i18n';
  import { keep, prefs } from './prefs.svelte';

  interface Props {
    folders: Folder[];
    items: Item[];
    /** The chosen folder; empty for all. */
    dir: string;
    onadd: () => void;
    onopen: (id: string) => void;
    onerror: (error: unknown) => void;
  }
  let { folders, items, dir = $bindable(), onadd, onopen, onerror }: Props = $props();

  const LANGUAGES = ['auto', 'de', 'en', 'fr', 'es', 'it'] as const;
  /** Rows shown at once; archives can hold thousands of recordings. */
  const ROWS = 60;

  let again = $state(false);
  let asking = $state(false);

  function flat(list: Folder[], depth = 0): { path: string; label: string }[] {
    return list.flatMap((f) => [{ path: f.path, label: '\u2003'.repeat(depth) + f.name }, ...flat(f.children, depth + 1)]);
  }
  const inside = (item: Item) =>
    !dir || item.dir === dir || (prefs.recursive && item.dir.startsWith(dir) && '/\\'.includes(item.dir[dir.length]));
  const has = (i: Item) => i.ready || i.has_text;

  let chosen = $derived(items.filter(inside));
  let todo = $derived(again ? chosen : chosen.filter((i) => !has(i)));
  let skipped = $derived(chosen.length - todo.length);
  let corrected = $derived(todo.filter((i) => i.corrected).length);
  let replaced = $derived(todo.filter(has).length);
  let byId = $derived(new Map(items.map((i) => [i.id, i])));
  let missing = $derived(convert.model && !convert.model.here);

  // During a run its recordings; otherwise those of the last run, then those that would be converted.
  let all = $derived<Entry[]>(
    convert.running
      ? convert.queue
      : [...convert.queue, ...todo.filter((i) => !convert.entry(i.id)).map((i): Entry => ({ id: i.id, state: 'waiting' }))],
  );
  let from = $derived(convert.running ? Math.max(0, convert.finished - 5) : 0);
  // Failures always stay in sight.
  let rows = $derived(all.filter((e, i) => e.state === 'failed' || (i >= from && i < from + ROWS)));

  const count = (n: number) => (n === 1 ? t('oneItem') : t('items', { n: formatNumber(n) }));
  const status = (e: Entry) =>
    e.state === 'active' ? `${Math.round(convert.progress * 100)} %` : t(({ waiting: 'convertWaits', done: 'convertDone', failed: 'convertFailed' } as const)[e.state]);

  let title = $derived.by(() => {
    if (convert.download !== null) return t('convertDownloading', { n: Math.round(convert.download * 100) });
    if (convert.stopping) return t('convertStopping');
    if (convert.running) return t('convertRunning', { n: formatNumber(convert.finished + 1), total: formatNumber(convert.queue.length) });
    if (!todo.length) return t(chosen.length ? 'convertNothing' : 'nothing');
    return again ? count(todo.length) : todo.length === 1 ? t('convertOne') : t('convertMany', { n: formatNumber(todo.length) });
  });

  async function start(sure = false) {
    if (!sure && (missing || replaced)) {
      asking = true;
      return;
    }
    asking = false;
    const ids = todo.map((i) => i.id);
    const force = again;
    again = false;
    await convert.start(ids, force).catch(onerror);
  }
</script>

<div class="page">
  <header>
    <div class="heading">
      <h1 role="status">{title}</h1>
      <p>
        {t(convert.running ? 'convertAwake' : 'convertLocal')}
        {#if convert.running && convert.graphics !== undefined}{convert.graphics ? t('convertOnCard', { name: convert.graphics }) : t('convertOnProcessor')}{/if}
      </p>
    </div>
    {#if convert.running}
      <button class="button big" disabled={convert.stopping} onclick={() => convert.stop().catch(onerror)}>{t('cancel')}</button>
    {:else}
      <button class="button primary big" disabled={!todo.length || asking} onclick={() => start()}>{t('convertStart')}</button>
    {/if}
  </header>

  {#if asking}
    <div class="ask" role="alert">
      <div>
        {#if missing}<p>{t('convertAskModel', { size: formatSize(convert.model.size) })}</p>{/if}
        {#if replaced}<p>{t(replaced === 1 ? 'convertAskOne' : 'convertAskMany', { n: formatNumber(replaced) })}</p>{/if}
        {#if corrected}<p>{t(corrected === 1 ? 'convertAskEdit' : 'convertAskEdits', { n: formatNumber(corrected) })}</p>{/if}
      </div>
      <button class="button primary" onclick={() => start(true)}>{t(missing ? 'convertLoad' : 'convertReplace')}</button>
      <button class="button" onclick={() => (asking = false)}>{t('cancel')}</button>
    </div>
  {/if}

  <fieldset disabled={convert.running} aria-label={t('convertOptions')}>
    <label>
      {t('convertFolder')}
      <select
        value={dir}
        onchange={(e) => {
          asking = false;
          if (e.currentTarget.value !== '+') dir = e.currentTarget.value;
          else {
            e.currentTarget.value = dir;
            onadd();
          }
        }}
      >
        <option value="">{t('convertAll')}</option>
        {#each flat(folders) as f (f.path)}<option value={f.path}>{f.label}</option>{/each}
        <option value="+">{t('convertOther')}</option>
      </select>
    </label>
    <label>
      {t('convertLanguage')}
      <select bind:value={prefs.language} onchange={keep}>
        {#each LANGUAGES as l (l)}<option value={l}>{t(`language_${l}`)}</option>{/each}
      </select>
    </label>
    <label>
      {t('convertModel')}
      <select
        value={convert.model?.id}
        onchange={(e) => {
          asking = false;
          prefs.model = e.currentTarget.value;
          keep();
        }}
      >
        {#each convert.models as m (m.id)}
          <option value={m.id}>{t(`model_${m.id}`)} ({formatSize(m.size)}{m.here ? '' : `, ${t('convertMissing')}`})</option>
        {/each}
      </select>
    </label>
    <div class="checks">
      <label class={{ off: !dir }}><input type="checkbox" disabled={!dir} bind:checked={prefs.recursive} onchange={keep} />{t('convertRecursive')}</label>
      <label><input type="checkbox" bind:checked={again} onchange={() => (asking = false)} />{t('convertAgain')}</label>
    </div>
  </fieldset>

  {#if rows.length || skipped}
    <section aria-label={t('convertQueue')}>
      {#each rows as e (e.id)}
        <div class="row">
          <div class="line">
            <span class="name"><b>{byId.get(e.id)?.title ?? e.id}</b><small>{byId.get(e.id)?.file ?? ''}</small></span>
            <span class={['state', e.state]}>{status(e)}</span>
            {#if e.state === 'done'}<button class="button small" onclick={() => onopen(e.id)}>{t('convertView')}</button>{/if}
          </div>
          {#if e.state === 'active'}
            <div class="bar"><div style:width="{convert.progress * 100}%"></div></div>
            <p class="live">{convert.live}</p>
          {:else if e.reason}
            <p class="reason">{e.reason}</p>
          {/if}
        </div>
      {/each}
      {#if all.length > rows.length}<p class="rest">{t('convertShown', { n: formatNumber(rows.length), total: formatNumber(all.length) })}</p>{/if}
      {#if skipped && !convert.running}<p class="rest">{t(skipped === 1 ? 'convertSkipOne' : 'convertSkip', { n: formatNumber(skipped) })}</p>{/if}
    </section>
  {/if}
</div>

<style>
  .page { flex: 1; display: flex; flex-direction: column; gap: 24px; overflow: auto; padding: 26px 40px 40px; }
  .page > * { width: 100%; max-width: 900px; margin: 0 auto; }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 14px 24px; }
  .heading { flex: 1 1 320px; }
  h1 { margin: 0; font-size: 24px; line-height: 1.25; font-weight: 650; font-variant-numeric: tabular-nums; }
  header p { margin: 4px 0 0; color: var(--mute); }
  .big { height: 42px; padding: 0 24px; border-radius: 10px; font-size: 15px; }
  .ask { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 12px; padding: 14px 20px; border-radius: 14px; background: var(--wash); }
  .ask div { flex: 1 1 320px; }
  .ask p { margin: 0; }
  .ask p + p { margin-top: 6px; }
  fieldset { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px 20px; min-width: 0; padding: 20px; border: 1px solid var(--line); border-radius: 14px; background: var(--pane); }
  fieldset > label { display: flex; flex-direction: column; gap: 6px; min-width: 0; font-size: 13px; color: var(--mute); }
  select { width: 100%; height: 38px; background: var(--bg); color: var(--ink); font-size: 14px; }
  .checks { grid-column: 1 / -1; display: flex; flex-wrap: wrap; gap: 8px 28px; }
  .checks label { display: flex; align-items: center; gap: 8px; }
  .off { opacity: 0.45; }
  section { flex: none; border: 1px solid var(--line); border-radius: 14px; background: var(--pane); overflow: hidden; }
  .row { padding: 12px 20px; }
  section > * + * { border-top: 1px solid var(--line); }
  .line { display: flex; align-items: center; gap: 14px; min-height: 32px; }
  .name { flex: 1; min-width: 0; }
  .name b, .name small { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .name b { font-weight: 600; }
  small { font-size: 12px; color: var(--mute); }
  .state { color: var(--mute); font-variant-numeric: tabular-nums; }
  .state.active, .state.failed { color: var(--accent); }
  .bar { height: 6px; margin-top: 10px; border-radius: 3px; background: var(--selected); overflow: hidden; }
  .bar div { height: 6px; background: var(--accent); }
  .live { min-height: 48px; margin: 12px 0 0; font-size: 16px; line-height: 1.5; }
  .reason { margin: 4px 0 0; font-size: 13px; color: var(--mute); overflow-wrap: anywhere; }
  .rest { margin: 0; padding: 13px 20px; font-size: 13px; color: var(--mute); }
  @media (max-width: 1000px) { fieldset { grid-template-columns: 1fr; } }
</style>
