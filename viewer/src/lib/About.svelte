<script lang="ts">
  import { onMount } from 'svelte';
  import * as api from './api';
  import { t } from './i18n';

  let { onclose, onerror }: { onclose: () => void; onerror: (error: unknown) => void } = $props();
  let dialog: HTMLDialogElement;
  let version = $state('');
  let licenses = $state<string | null>(null);

  onMount(() => {
    dialog.showModal();
    api.version().then((v) => (version = v), onerror);
  });

  async function show() {
    try {
      const answer = await fetch('/licenses.txt');
      const text = await answer.text();
      // The development server answers with the start page if the list was not made yet.
      if (!answer.ok || text.startsWith('<')) throw new Error('licenses.txt');
      licenses = text;
    } catch (e) {
      onerror(e);
    }
  }
</script>

{#snippet link(target: api.Link, label: string)}
  <button class="link" onclick={() => api.openLink(target).catch(onerror)}>{label}</button>
{/snippet}

<dialog bind:this={dialog} class={{ wide: licenses !== null }} aria-label={t('about')} {onclose}>
  {#if licenses === null}
    <h1>BatchSTT</h1>
    <p class="mute">Version {version}</p>
    <!-- Raphael's wording, the same in every language. -->
    <p>Copyright 2026 Raphael Kirchner<br />Code: Apache-2.0, icon: all rights reserved</p>
    <p>{@render link('repo', 'github.com/rphki/batch-stt')}</p>
    <hr />
    <p>{t('aboutWorkshops')} {@render link('rphki', 'rphki.com')}</p>
    <p>{t('aboutConsulting')} {@render link('customwebcode', 'customwebcode.com')}</p>
  {:else}
    <h1>{t('aboutLicenses')}</h1>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <pre tabindex="0">{licenses}</pre>
  {/if}
  <footer>
    {#if licenses === null}
      <button class="button" onclick={show}>{t('aboutLicenses')}</button>
    {:else}
      <button class="button" onclick={() => (licenses = null)}>{t('back')}</button>
    {/if}
    <button class="button primary" onclick={() => dialog.close()}>{t('close')}</button>
  </footer>
</dialog>

<style>
  dialog { width: min(460px, 90vw); padding: 26px 28px 22px; border: 1px solid var(--line); border-radius: 14px; background: var(--pane); color: var(--ink); }
  dialog.wide { width: min(820px, 92vw); }
  dialog::backdrop { background: rgb(0 0 0 / 35%); }
  h1 { margin: 0; font-size: 22px; font-weight: 650; }
  p { margin: 12px 0 0; }
  .mute { margin-top: 2px; color: var(--mute); }
  hr { margin: 18px 0 4px; border: 0; border-top: 1px solid var(--line); }
  .link { padding: 0; border: 0; background: transparent; color: var(--accent); text-decoration: underline; text-underline-offset: 3px; cursor: pointer; }
  pre { height: 60vh; margin: 14px 0 0; padding: 14px; overflow: auto; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); font-size: 12px; white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
  footer { display: flex; justify-content: flex-end; gap: 8px; margin-top: 22px; }
</style>
