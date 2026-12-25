<script lang="ts">
  import { onMount } from 'svelte';
  import * as api from './api';
  import { t } from './i18n';
  import icon from '../../src-tauri/icons/128x128@2x.png';
  import photo from '../photo/raphael-kirchner.webp';

  let { onclose, onerror }: { onclose: () => void; onerror: (error: unknown) => void } = $props();
  let dialog: HTMLDialogElement;
  let version = $state('');
  let licenses = $state<string | null>(null);

  onMount(() => {
    dialog.showModal();
    // Otherwise the first link has the focus.
    dialog.focus();
    api.version().then((v) => (version = v), onerror);
  });

  async function show() {
    try {
      const answer = await fetch('/licenses.txt');
      const text = await answer.text();
      // The development server answers with the start page if the list was not made yet.
      if (!answer.ok || text.startsWith('<')) throw new Error('licenses.txt');
      licenses = text;
      dialog.focus();
    } catch (e) {
      onerror(e);
    }
  }

  function back() {
    licenses = null;
    dialog.focus();
  }

  /** The backdrop belongs to the dialog, so only the position tells the two apart. */
  function pressed(e: PointerEvent) {
    const box = dialog.getBoundingClientRect();
    const inside = e.clientX >= box.left && e.clientX <= box.right && e.clientY >= box.top && e.clientY <= box.bottom;
    if (!inside) dialog.close();
  }
</script>

{#snippet link(target: api.Link, label: string)}
  <button class="link" onclick={() => api.openLink(target).catch(onerror)}>{label}</button>
{/snippet}

<dialog bind:this={dialog} tabindex="-1" class={{ wide: licenses !== null }} aria-label={t('about')} onpointerdown={pressed} {onclose}>
  {#if licenses === null}
    <header>
      <div>
        <h1>BatchSTT</h1>
        <p class="mute">Version {version}</p>
      </div>
      <img class="icon" src={icon} alt="" />
    </header>
    <!-- Raphael's wording, the same in every language. -->
    <p>
      Copyright 2026 Raphael Kirchner<br />
      Licence: Apache-2.0 • Icon &amp; photo: all rights reserved<br />
      Powered by <button class="link" onclick={show}>open source software</button>
    </p>
    <p>{@render link('repo', 'github.com/rphki/batch-stt')}</p>
    <section>
      <p>{t('aboutBuilt')}<br />{t('aboutWorkshops')} {@render link('rphki', 'rphki.com')}</p>
      <p>{t('aboutConsulting')}<br />{@render link('customwebcode', 'customwebcode.com')}</p>
      <img class="photo" src={photo} alt="Raphael Kirchner" />
    </section>
  {:else}
    <h1>{t('aboutLicenses')}</h1>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <pre tabindex="0">{licenses}</pre>
    <footer><button class="button" onclick={back}>{t('back')}</button></footer>
  {/if}
</dialog>

<style>
  dialog { width: min(460px, 90vw); padding: 26px 28px 28px; border: 1px solid var(--line); border-radius: 14px; background: var(--pane); color: var(--ink); }
  dialog.wide { width: min(820px, 92vw); }
  dialog::backdrop { background: rgb(0 0 0 / 35%); }
  /* No focus ring in this window. Reached by keyboard, a link gets a thicker line instead. */
  dialog, dialog :focus-visible { outline: none; }
  .link:focus-visible { text-decoration-thickness: 2px; }
  .button:focus-visible { background: var(--wash); }
  header { display: flex; justify-content: space-between; }
  h1 { margin: 0; font-size: 22px; font-weight: 650; }
  p { margin: 12px 0 0; }
  .mute { margin-top: 2px; color: var(--mute); }
  /* The file has a transparent edge: what is seen is 84px wide, like the photo. */
  .icon { flex: none; width: 104px; height: 104px; margin: -9px -10px -32px 0; }
  section { position: relative; margin-top: 20px; padding: 18px 94px 0 0; border-top: 1px solid var(--line); }
  section p:first-child { margin-top: 0; }
  .photo { position: absolute; right: 0; bottom: 0; width: 84px; height: 84px; border-radius: 50%; }
  .link { padding: 0; border: 0; background: transparent; color: var(--accent); text-decoration: underline; text-underline-offset: 3px; cursor: pointer; }
  pre { height: 60vh; margin: 14px 0 0; padding: 14px; overflow: auto; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); font-size: 12px; white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
  footer { display: flex; justify-content: flex-end; margin-top: 22px; }
</style>
