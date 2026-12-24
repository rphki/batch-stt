<script lang="ts">
  import { ai } from './ai.svelte';
  import * as api from './api';
  import type { Detail } from './api';
  import Icon from './Icon.svelte';
  import { formatTime, t } from './i18n';
  import type { Player } from './player.svelte';
  import { keep, prefs } from './prefs.svelte';

  interface Props {
    detail: Detail;
    player: Player;
    oncompile: () => void;
    onerror: (error: unknown) => void;
  }
  let { detail, player, oncompile, onerror }: Props = $props();
  let source = $state(false);
  let saved = $state(false);
  let text = $derived(detail.kompilat);
  let job = $derived(ai.jobs[detail.id]);

  const isPlaying = (s: { start: number; end: number }) =>
    player.playing && player.position >= s.start && player.position < s.end;

  async function save() {
    try {
      if (!(await api.saveMarkdown(detail.id))) return;
      saved = true;
      setTimeout(() => (saved = false), 1800);
    } catch (e) {
      onerror(e);
    }
  }
</script>

{#if job?.kind === 'compile'}
  <div class="intro">
    <h2>{t('aiTextBusy')}</h2>
    <progress value={job.progress || undefined} aria-label={t('aiTextBusy')}></progress>
    <button class="button" onclick={() => api.aiCancel(detail.id)}>{t('cancel')}</button>
  </div>
{:else if text}
  <div class="options">
    <label><input class="switch" type="checkbox" role="switch" bind:checked={prefs.compare} onchange={keep} />{t('aiCompare')}</label>
    <label><input type="checkbox" bind:checked={source} />{t('aiSource')}</label>
    <span class="about">{t('aiTextModel', { model: text.model })}{#if text.stale}. <b>{t('aiTextStale')}</b>{/if}</span>
    <button class="button small" onclick={save}>{t(saved ? 'aiTextSaved' : 'aiTextSave')}</button>
    <button class="button small" disabled={!!job} onclick={oncompile}>{t('aiTextAgain')}</button>
  </div>
  {#if prefs.compare}
    {#each text.sections as section, i (i)}
      <section>
        <div class="original">
          <button
            class="button small"
            aria-label={t(isPlaying(section) ? 'pauseAt' : 'playAt', { time: formatTime(section.start) })}
            onclick={() => (isPlaying(section) ? player.pause() : player.play(section.start, section.end))}
          >
            <Icon name={isPlaying(section) ? 'pause' : 'play'} />{formatTime(section.start)}
          </button>
          <p>{section.original}</p>
        </div>
        {#if source}
          <pre>{section.markdown}</pre>
        {:else}
          <!-- Reduced to harmless markup by the Rust side. -->
          <div class="pretty">{@html section.html}</div>
        {/if}
      </section>
    {/each}
  {:else}
    <article>
      {#if source}
        <pre>{text.markdown}</pre>
      {:else}
        {#each text.sections as section, i (i)}
          <!-- Reduced to harmless markup by the Rust side. -->
          <div class={['pretty', { headed: /^\s*<h[1-6]/.test(section.html) }]}>{@html section.html}</div>
        {/each}
      {/if}
    </article>
  {/if}
{:else}
  <div class="intro">
    <h2>{t('aiTextTitle')}</h2>
    <p>{t('aiTextIntro')}</p>
    <button class="button ai" disabled={!!job} onclick={oncompile}><Icon name="ai" size={14} />{t('aiTextStart')}</button>
  </div>
{/if}

<style>
  .intro { display: flex; flex-direction: column; align-items: flex-start; gap: 14px; max-width: 560px; padding: 18px 10px; font-size: 15px; }
  h2 { margin: 0; font-size: 18px; }
  .intro p { margin: 0; }
  progress { width: 100%; accent-color: var(--ai); }
  .options { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 18px; max-width: 1080px; padding: 0 10px 12px; font-size: 13px; color: var(--mute); }
  .options label { display: flex; align-items: center; gap: 7px; }
  .options input { accent-color: var(--ai); }
  .switch { flex: none; appearance: none; -webkit-appearance: none; width: 34px; height: 20px; margin: 0; padding: 2px; border-radius: 10px; background: var(--wave); transition: background 0.15s; }
  .switch::before { content: ''; display: block; width: 16px; height: 16px; border-radius: 50%; background: var(--pane); transition: transform 0.15s; }
  .switch:checked { background: var(--ai); }
  .switch:checked::before { transform: translateX(14px); }
  .about { flex: 1 1 240px; }
  .about b { color: var(--ink); }
  section, article { margin: 0 10px; font-size: 16px; line-height: 1.6; user-select: text; -webkit-user-select: text; }
  section { display: grid; grid-template-columns: minmax(0, 5fr) minmax(0, 6fr); gap: 12px 28px; max-width: 1080px; padding: 14px 0; border-top: 1px solid var(--line); }
  article { max-width: 720px; padding: 4px 0; }
  article .pretty + .pretty { margin-top: 14px; }
  article .pretty + .headed { margin-top: 26px; }
  .original { font-size: 15px; color: var(--mute); }
  .original p { margin: 6px 0 0; }
  .original .button { display: flex; align-items: center; gap: 7px; font-variant-numeric: tabular-nums; }
  pre { margin: 0; font: 14px/1.6 ui-monospace, 'SF Mono', Consolas, monospace; white-space: pre-wrap; overflow-wrap: anywhere; }
  .pretty :global(p) { margin: 0 0 10px; }
  .pretty :global(:first-child) { margin-top: 0; }
  .pretty :global(:last-child) { margin-bottom: 0; }
  .pretty :global(:is(h1, h2, h3, h4)) { margin: 0 0 4px; font-size: 18px; line-height: 1.35; }
  .pretty :global(:is(ul, ol)) { padding-left: 22px; }
</style>
