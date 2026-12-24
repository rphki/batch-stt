<script lang="ts">
  import Icon from './Icon.svelte';
  import { formatNumber, formatTime, t } from './i18n';
  import { BARS, type Player } from './player.svelte';

  interface Props {
    player: Player;
    ontoggle: () => void;
    onstep: (by: number) => void;
  }
  let { player, ontoggle, onstep }: Props = $props();
  let bars = $derived(player.bars.length ? player.bars : new Array(BARS).fill(8));
  let progress = $derived(player.duration ? player.position / player.duration : 0);
  let speed = $derived(formatNumber(player.speed));
</script>

<footer>
  <button class="round" aria-label={t('previous')} onclick={() => onstep(-1)}><Icon name="previous" size={14} /></button>
  <button class="round main" aria-label={t(player.playing ? 'pause' : 'play')} disabled={player.state === 'failed'} onclick={ontoggle}>
    <Icon name={player.playing ? 'pause' : 'play'} size={17} />
  </button>
  <button class="round" aria-label={t('next')} onclick={() => onstep(1)}><Icon name="next" size={14} /></button>
  {#if player.state === 'ready'}
    <time>{formatTime(player.position)}</time>
    <div class="wave">
      {#each bars as bar, i (i)}
        <span class={{ past: i / BARS < progress }} style:height="{Math.max(6, bar)}%"></span>
      {/each}
      <input type="range" min="0" max={player.duration} step="0.1" value={player.position} aria-label={t('position')} aria-valuetext={formatTime(player.position)} oninput={(e) => player.seek(+e.currentTarget.value)} />
    </div>
    <time>{formatTime(player.duration)}</time>
  {:else}
    <p role="status">{t(player.state === 'failed' ? 'cannotPlay' : 'converting')}</p>
  {/if}
  <button class="button" aria-label={t('speed', { n: speed })} onclick={() => player.nextSpeed()}>{speed}×</button>
</footer>

<style>
  footer { display: flex; align-items: center; gap: 8px; padding: 12px 28px; border-top: 1px solid var(--line); background: var(--pane); }
  .round { display: grid; place-items: center; width: 36px; height: 36px; padding: 0; border: 0; border-radius: 50%; background: transparent; }
  .round:not(.main):hover { background: var(--hover); }
  .main { width: 44px; height: 44px; background: var(--accent); color: var(--on-accent); }
  time { min-width: 44px; text-align: center; font-size: 13px; font-variant-numeric: tabular-nums; }
  .wave { position: relative; flex: 1; height: 40px; display: flex; align-items: center; gap: 1px; min-width: 0; }
  .wave span { flex: 1; min-width: 0; border-radius: 1px; background: var(--wave); }
  .wave .past { background: var(--accent); }
  .wave:has(input:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: 4px; }
  input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; }
  p { flex: 1; margin: 0; padding: 0 12px; color: var(--mute); }
  .button { min-width: 56px; font-variant-numeric: tabular-nums; }
</style>
