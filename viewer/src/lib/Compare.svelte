<script lang="ts">
  import { compare, type Word } from './ai.svelte';
  import { t } from './i18n';

  interface Props {
    before: string;
    after: string;
    onundo: () => void;
    onclose: () => void;
  }
  let { before, after, onundo, onclose }: Props = $props();
  let [left, right] = $derived(compare(before, after));
</script>

{#snippet line(words: Word[], Tag: 'del' | 'ins')}
  <p>
    {#each words as word, i (i)}{#if word.changed}<svelte:element this={Tag}>{word.text}</svelte:element>{:else}{word.text}{/if}{/each}
  </p>
{/snippet}

<div class="compare">
  <h3>{t('original')}</h3>
  {@render line(left, 'del')}
  <h3>{t('aiCleaned')}</h3>
  {@render line(right, 'ins')}
  <div>
    <button class="button small" onclick={onundo}>{t('aiTakeOriginal')}</button>
    <button class="button small quiet" onclick={onclose}>{t('close')}</button>
  </div>
</div>

<style>
  .compare { grid-column: 2 / -1; margin: 6px 0; padding: 12px 14px; border-radius: 9px; background: var(--ai-wash); font-size: 15px; user-select: text; -webkit-user-select: text; }
  h3 { margin: 0 0 2px; font-size: 12px; font-weight: 600; color: var(--ai); }
  p { margin: 0 0 8px; line-height: 1.5; }
  del, ins { font-weight: 650; }
  ins { text-decoration: none; }
  div div { display: flex; gap: 8px; margin-top: 10px; }
</style>
