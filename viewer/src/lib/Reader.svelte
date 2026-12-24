<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import type { Detail, Item, Segment } from './api';
  import { ai, type Job } from './ai.svelte';
  import * as api from './api';
  import { convert } from './convert.svelte';
  import Compare from './Compare.svelte';
  import Icon from './Icon.svelte';
  import { formatDate, formatTime, t } from './i18n';
  import Kompilat from './Kompilat.svelte';
  import { Player } from './player.svelte';
  import PlayerBar from './PlayerBar.svelte';

  interface Props {
    item: Item;
    detail: Detail;
    onchange: (detail: Detail) => void;
    onerror: (error: unknown) => void;
    onsetup: () => void;
    onconvert: (id: string) => void;
  }
  let { item, detail, onchange, onerror, onsetup, onconvert }: Props = $props();

  // This component is created anew for each recording.
  // svelte-ignore state_referenced_locally
  const { id, segments: initial } = detail;
  const player = new Player();
  void player.open(id, initial[initial.length - 1]?.end ?? 0);
  onDestroy(() => {
    void commit();
    player.close();
  });

  let tab = $state<'segments' | 'kompilat' | 'text'>('segments');
  let markUnsure = $state(true);
  let single = $state(true);
  let editing = $state<number | null>(null);
  let draft = $state('');
  // Kept apart from `segments`: those belong to the next recording once this one is closed.
  let correcting = { key: '', before: '' };
  let originals = $state<Record<string, boolean>>({});
  let copied = $state(false);
  let list = $state<HTMLElement>();

  let segments = $derived(detail.segments);
  let active = $derived.by(() => {
    if (!player.playing && player.position === 0) return -1;
    // The last segment that has begun: pauses between segments belong to the one before.
    let found = -1;
    for (let i = 0; i < segments.length && segments[i].start <= player.position; i++) found = i;
    return found;
  });
  /** The segment whose AI change is shown next to the original. */
  let look = $state<string | null>(null);
  /** A job for a service outside the network, waiting for a yes. */
  let asking = $state<Omit<Job, 'progress'> | null>(null);
  /** Segments the model saw and left as they are. */
  let unchanged = $state<Record<string, boolean>>({});
  let notice = $state('');

  let job = $derived(ai.jobs[id]);
  let aiCount = $derived(segments.filter((s) => s.ai !== null && s.edited === null).length);
  const canClean = (s: Segment) => s.ai === null && s.edited === null && !!s.original && !detail.cleaned && !unchanged[s.key];
  const textOf = (s: Segment) => s.edited ?? s.ai ?? s.original;
  const shownText = (s: Segment) => (originals[s.key] ? s.original : textOf(s));
  const isPlaying = (i: number) => player.playing && active === i;
  let textNote = $derived.by(() => {
    if (detail.text === detail.compiled) return t('fresh');
    return t(segments.some((s) => textOf(s) !== s.original) ? 'stale' : 'asWhisper');
  });

  $effect(() => {
    if (player.playing && active >= 0) {
      list?.children[active]?.scrollIntoView({ block: 'nearest' });
    }
  });

  async function change(action: Promise<Detail>): Promise<boolean> {
    try {
      onchange(await action);
      return true;
    } catch (e) {
      onerror(e);
      return false;
    }
  }

  function toggle(i: number) {
    if (isPlaying(i)) player.pause();
    else player.play(segments[i].start, single ? segments[i].end : null);
  }

  function step(by: number) {
    const i = Math.min(segments.length - 1, Math.max(0, active + by));
    if (!segments[i]) return;
    if (player.playing) player.play(segments[i].start, single ? segments[i].end : null);
    else player.seek(segments[i].start);
  }

  function toggleAll() {
    player.toggle(single && segments.length ? segments[Math.max(0, active)].end : null);
  }

  async function run(next: Omit<Job, 'progress'>, sure = false) {
    asking = null;
    notice = '';
    if (!ai.service || !ai.service.model) {
      if (ai.service) onerror({ name: 'noModel', message: '' });
      return onsetup();
    }
    if (!(await commit())) return;
    if (!ai.service.private && !sure) {
      asking = next;
      return;
    }
    look = null;
    try {
      const after = await ai.run(id, next, onchange);
      if (after && next.key && after.segments.find((s) => s.key === next.key)?.ai === null) {
        unchanged[next.key] = true;
        notice = t('aiUnchanged');
      }
    } catch (e) {
      onerror(e);
    }
  }

  async function undo(key: string | null) {
    if (await change(api.aiUndo(id, key))) look = null;
  }

  async function edit(i: number) {
    if (!(await commit())) return;
    editing = i;
    correcting = { key: segments[i].key, before: textOf(segments[i]) };
    draft = correcting.before;
    originals[correcting.key] = false;
    await tick();
    list?.querySelector('textarea')?.focus();
  }

  /** Saves the open correction. False if that failed; the text then stays open. */
  async function commit(): Promise<boolean> {
    if (editing === null) return true;
    const { key, before } = correcting;
    if (draft.trim() !== before && !(await change(api.saveText(id, key, draft)))) return false;
    editing = null;
    return true;
  }

  async function restore() {
    if (editing !== null && (await change(api.saveText(id, correcting.key, null)))) editing = null;
  }

  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') editing = null;
    else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void commit();
    else return;
    e.preventDefault();
  }

  function copyText(): string {
    if (tab === 'text') return detail.text;
    return (tab === 'kompilat' && detail.kompilat?.markdown) || detail.compiled;
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(copyText());
      copied = true;
      setTimeout(() => (copied = false), 1800);
    } catch (e) {
      onerror(e);
    }
  }
</script>

<header>
  <div class="heading">
    <h1>{item.title}</h1>
    <p>{formatDate(item.modified)}, {item.file}</p>
  </div>
  <button class="button state" aria-pressed={detail.important} onclick={() => change(api.setImportant(id, !detail.important))}>
    <span class={{ on: detail.important }}><Icon name="star" size={13} outline={!detail.important} /></span>{t('star')}
  </button>
  <!-- The same dot as in the list: it is there as long as something is left to do. -->
  <button class="button state" aria-pressed={detail.done} title={t(detail.done ? 'doneHint' : 'openHint')} onclick={() => change(api.setDone(id, !detail.done))}>
    <span class={{ on: !detail.done }}><Icon name="dot" size={13} outline={detail.done} /></span>{t('done')}
  </button>
  {#if item.ready}<button class="button" onclick={copy}>{t(copied ? 'copied' : 'copy')}</button>{/if}
</header>

{#if item.ready}
  <div class="tools">
    <div class="tabs" role="group" aria-label={t('view')}>
      <button aria-pressed={tab === 'segments'} onclick={() => (tab = 'segments')}>{t('segments')}</button>
      <button aria-pressed={tab === 'kompilat'} onclick={async () => (await commit()) && (tab = 'kompilat')}>{t('aiText')}</button>
      <button aria-pressed={tab === 'text'} onclick={async () => (await commit()) && (tab = 'text')}>{t('textFile')}</button>
    </div>
    {#if tab === 'text'}
      <span class="note">{textNote}</span>
      <span class="tip" title={t(detail.text === detail.compiled ? 'rewriteOff' : 'rewriteHint')}>
        <button class="button primary" disabled={detail.text === detail.compiled} onclick={() => change(api.writeText(id))}>{t('rewrite')}</button>
      </span>
    {:else}
      <label class="service">
        <span><Icon name="ai" size={14} /></span>{t('ai')}
        <select
          aria-label={t('aiChoose')}
          value={ai.current ?? ''}
          disabled={!!job}
          onchange={(e) => {
            asking = null;
            if (e.currentTarget.value) ai.use(e.currentTarget.value).catch(onerror);
            else onsetup();
          }}
        >
          {#if !ai.service && ai.services.length}<option value="" disabled>{t('aiPick')}</option>{/if}
          {#each ai.services as s (s.id)}<option value={s.id}>{s.name} ({t(s.private ? 'aiPrivate' : s.kind === 'local' ? 'aiPublic' : 'aiCloud')})</option>{/each}
          {#if !ai.services.length}<option value="">–</option>{/if}
        </select>
        {#if !ai.services.length}<button class="button small" onclick={onsetup}>{t('aiSetupOption')}</button>{/if}
      </label>
    {/if}
  </div>
  {#if tab === 'segments'}
    <div class="tools second">
      <label><input type="checkbox" bind:checked={markUnsure} />{t('markUnsure')}</label>
      <label><input type="checkbox" bind:checked={single} />{t('single')}</label>
      <span class="note" role="status">
        {#if job?.kind === 'clean'}{t('aiCleaning', { n: Math.round(job.progress * 100) })}
        {:else if notice}{notice}
        {:else if detail.cleaned || aiCount}{t('aiChanged', { n: aiCount, total: segments.length })}{/if}
      </span>
      {#if job && job.kind !== 'compile'}
        <button class="button small" onclick={() => api.aiCancel(id)}>{t('cancel')}</button>
      {:else}
        {#if aiCount || detail.cleaned}<button class="button small" disabled={!!job} onclick={() => undo(null)}>{t('aiUndoAll')}</button>{/if}
        {#if !detail.cleaned}<button class="button small ai" disabled={!!job} onclick={() => run({ kind: 'clean' })}><Icon name="ai" size={14} />{t('aiCleanAll')}</button>{/if}
      {/if}
    </div>
  {/if}
  {#if asking && ai.service}
    <div class="ask" role="alert">
      <span>{t(asking.kind === 'one' ? 'aiAskOne' : 'aiAskAll', { name: ai.service.name })}</span>
      <button class="button send" onclick={() => asking && run(asking, true)}>{t('aiSend')}</button>
      <button class="button" onclick={() => (asking = null)}>{t('cancel')}</button>
    </div>
  {/if}
{/if}

<div class="scroll">
  {#if !item.ready}
    <div class="pending">
      <p>{t('notReadyLong')}{#if item.has_text}{' '}{t('convertAskText')}{/if}</p>
      {#if convert.entry(id)?.state === 'active'}
        <p role="status">{t('nowConverting', { n: Math.round(convert.progress * 100) })}</p>
        <p>{convert.live}</p>
      {:else if convert.busy(id)}
        <p role="status">{t('convertWaits')}</p>
      {:else if convert.models.length}
        {#if convert.entry(id)?.reason}<p role="alert">{convert.entry(id)?.reason}</p>{/if}
        <button class="button primary" disabled={convert.stopping} onclick={() => onconvert(id)}>{t('convert')}</button>
      {/if}
    </div>
  {:else if tab === 'text'}
    <p class="file">{detail.text}</p>
  {:else if tab === 'kompilat'}
    <Kompilat {detail} {player} {onerror} oncompile={() => run({ kind: 'compile' })} />
  {:else}
    <ol bind:this={list}>
      {#each segments as segment, i (i)}
        <li class={{ active: active === i }}>
          <button class="play" aria-label={t(isPlaying(i) ? 'pauseAt' : 'playAt', { time: formatTime(segment.start) })} onclick={() => toggle(i)}>
            <Icon name={isPlaying(i) ? 'pause' : 'play'} />{formatTime(segment.start)}
          </button>
          {#if editing === i}
            <div class="editor">
              <textarea rows="3" aria-label={t('correctAt', { time: formatTime(segment.start) })} bind:value={draft} onkeydown={keys}></textarea>
              <div>
                <button class="button small primary" onclick={commit}>{t('save')}</button>
                <button class="button small" onclick={() => (editing = null)}>{t('cancel')}</button>
                {#if textOf(segment) !== segment.original}<button class="button small quiet" onclick={restore}>{t('restore')}</button>{/if}
              </div>
            </div>
          {:else}
            <p class="text">
              {#if shownText(segment)}<span class={{ unsure: markUnsure && segment.unsure && segment.edited === null && segment.ai === null }}>{shownText(segment)}</span>{:else}<i>{t('empty')}</i>{/if}
              {#if segment.ai !== null && segment.edited === null}
                <button
                  class="mark"
                  aria-expanded={look === segment.key}
                  aria-label={t('aiLook', { time: formatTime(segment.start) })}
                  title={t('aiLookHint')}
                  onclick={() => (look = look === segment.key ? null : segment.key)}><Icon name="ai" size={14} /></button>
              {/if}
            </p>
            <div class="actions">
              {#if canClean(segment) && !(job && job.key !== segment.key)}
                <button
                  class={['mark', 'clean', { edit: !(markUnsure && segment.unsure) && !job, busy: !!job }]}
                  disabled={!!job}
                  aria-label={t('aiCleanAt', { time: formatTime(segment.start) })}
                  title={t('aiCleanOne')}
                  onclick={() => run({ kind: 'one', key: segment.key })}><Icon name="ai" size={14} /></button>
              {/if}
              {#if segment.edited !== null}
                <button class="button small" aria-pressed={!!originals[segment.key]} onclick={() => (originals[segment.key] = !originals[segment.key])}>{t('original')}</button>
              {/if}
              <button class="button small edit" aria-label={t('correctAt', { time: formatTime(segment.start) })} onclick={() => edit(i)}>{t('correct')}</button>
            </div>
            {#if look === segment.key && segment.ai !== null && segment.edited === null}
              <Compare before={segment.original} after={segment.ai} onundo={() => undo(segment.key)} onclose={() => (look = null)} />
            {/if}
          {/if}
        </li>
      {/each}
    </ol>
  {/if}
</div>

<PlayerBar {player} ontoggle={toggleAll} onstep={step} />

<style>
  header { display: flex; align-items: flex-start; flex-wrap: wrap; gap: 8px; padding: 18px 28px 14px; border-bottom: 1px solid var(--line); }
  .heading { flex: 1 1 260px; min-width: 0; }
  h1 { margin: 0; font-size: 21px; line-height: 1.25; font-weight: 650; overflow-wrap: anywhere; }
  .heading p { margin: 4px 0 0; font-size: 13px; color: var(--mute); }
  .state { display: flex; align-items: center; gap: 7px; }
  .state span { display: flex; color: var(--mute); opacity: 0.7; }
  .state .on { color: var(--accent); opacity: 1; }
  /* A disabled button swallows the pointer, and with it the tooltip around it. */
  .tip button:disabled { pointer-events: none; }
  .tools { display: flex; align-items: center; flex-wrap: wrap; gap: 8px 20px; padding: 10px 28px; min-height: 54px; font-size: 13px; color: var(--mute); }
  .tools label { display: flex; align-items: center; gap: 7px; }
  .second { min-height: 0; padding-top: 0; }
  .service { margin-left: auto; }
  .service span { display: flex; color: var(--ai); }
  .service select { height: 32px; max-width: 230px; color: var(--ink); }
  .ask { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 12px; margin: 0 28px 10px; padding: 12px 16px; border-radius: 10px; background: var(--ai-wash); }
  .ask span { flex: 1 1 260px; }
  .send { border-color: transparent; background: var(--ai); color: var(--pane); font-weight: 600; }
  .mark { display: inline-flex; align-items: center; justify-content: center; width: 26px; height: 24px; margin-left: 5px; padding: 0; border: 0; border-radius: 6px; background: var(--ai-wash); color: var(--ai); vertical-align: middle; }
  .clean { width: 32px; height: 30px; margin: 0; }
  .busy { animation: pulse 1s ease-in-out infinite alternate; }
  @keyframes pulse { from { opacity: 0.35; } }
  .note { flex: 1; }
  .tabs { display: flex; gap: 2px; padding: 2px; border-radius: 9px; background: var(--selected); }
  .tabs button { height: 30px; padding: 0 13px; border: 0; border-radius: 7px; background: transparent; color: var(--ink); }
  .tabs button[aria-pressed='true'] { background: var(--pane); }
  .scroll { flex: 1; min-height: 0; overflow: auto; padding: 0 18px 24px; }
  .pending, .file { max-width: 700px; margin: 14px 10px; font-size: 16px; line-height: 1.6; }
  .file { white-space: pre-line; user-select: text; -webkit-user-select: text; }
  ol { max-width: 900px; margin: 0; padding: 0; list-style: none; }
  li { display: grid; grid-template-columns: minmax(74px, auto) minmax(0, 1fr) auto; column-gap: 10px; align-items: start; padding: 6px 10px; border-radius: 9px; scroll-margin: 60px; content-visibility: auto; contain-intrinsic-size: auto 42px; }
  li.active { background: var(--wash); }
  .play { display: flex; align-items: center; gap: 7px; height: 30px; padding: 0 8px; border: 0; border-radius: 7px; background: transparent; color: var(--mute); font-size: 13px; font-variant-numeric: tabular-nums; }
  .play:hover { background: var(--hover); }
  .active .play { color: var(--accent); }
  .text { margin: 0; padding-top: 3px; font-size: 16px; line-height: 1.5; user-select: text; -webkit-user-select: text; }
  .text i { color: var(--mute); }
  .unsure { text-decoration: underline dotted var(--accent) 1.5px; text-underline-offset: 5px; }
  .actions { display: flex; gap: 6px; }
  .edit { opacity: 0; }
  li:hover .edit, .edit:focus-visible { opacity: 1; }
  @media (hover: none) { .edit { opacity: 1; } }
  .editor { grid-column: 2 / -1; display: flex; flex-direction: column; gap: 8px; padding-bottom: 4px; }
  .editor div { display: flex; gap: 8px; }
  textarea { width: 100%; padding: 8px 10px; border: 1px solid var(--accent); border-radius: 8px; background: var(--pane); font-size: 16px; line-height: 1.5; resize: vertical; }
</style>
