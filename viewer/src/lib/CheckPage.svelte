<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import * as api from './api';
  import type { Hardware, SpeechModel } from './api';
  import { convert, explain } from './convert.svelte';
  import { formatNumber, formatSize, t } from './i18n';
  import { keep, prefs, useGraphics } from './prefs.svelte';

  interface Props {
    onerror: (error: unknown) => void;
    /** On the first start: goes on to the program. */
    onnext?: () => void;
    /** Later: opens the AI services. */
    onsetup?: () => void;
  }
  let { onerror, onnext, onsetup }: Props = $props();

  const GB = 2 ** 30;
  let hardware = $state.raw<Hardware | null>(null);
  let running = $state(false);
  /** Of the download, from 0 to 1. */
  let loaded = $state(0);
  let failed = $state('');

  /** Computers report a little less than what is built in. */
  const gigabytes = (bytes: number) => formatNumber(bytes < 4 * GB ? Math.round((bytes / GB) * 10) / 10 : Math.round(bytes / GB / 2) * 2);

  let facts = $derived.by(() => {
    if (!hardware) return '';
    const { cpu, ram, vram, unified } = hardware;
    const graphics = vram ? t('checkVram', { n: gigabytes(vram) }) : t('checkNoVram');
    return [cpu, ram && t('checkRam', { n: gigabytes(ram) }), !unified && graphics].filter(Boolean).join(', ');
  });

  /**
   * Where a language model has to fit in. Experience: usable on an M5 with 24 GB, where a model
   * of 9 GB runs. The rest is a guess from the size of the models.
   */
  let ai = $derived.by((): 'checkAiGood' | 'checkAiTry' | 'checkAiNo' | null => {
    if (!hardware) return null;
    const room = (hardware.unified ? hardware.ram : hardware.vram) / GB;
    const [good, some] = hardware.unified ? [23, 15] : [11.5, 7.5];
    return room >= good ? 'checkAiGood' : room >= some ? 'checkAiTry' : 'checkAiNo';
  });

  /** Seconds that a graphics card spends on one minute of sound whatever the model; from an M5. */
  const FIXED = 0.2;
  /** Minutes for one hour of sound, which is the same as seconds for one minute. */
  function minutes(m: SpeechModel): number {
    if (!prefs.graphics || !useGraphics()) return (60 * m.cost) / prefs.speed;
    // The costs are those of the processor. They fit for a card too, once the fixed part is off.
    return FIXED + Math.max(60 / prefs.graphics - FIXED, 0.02) * m.cost;
  }
  function duration(m: SpeechModel): string {
    const n = minutes(m);
    if (n < 1) return t('checkUnderMinute');
    if (n < 1.5) return t('checkOneMinute');
    if (n < 90) return t('checkMinutes', { n: formatNumber(n < 10 ? Math.round(n) : Math.round(n / 5) * 5) });
    return t('checkHours', { n: formatNumber(n < 600 ? Math.round(n / 30) / 2 : Math.round(n / 60)) });
  }
  /** Cards with memory of their own need room for the model; the others use that of the computer. */
  function fits(m: SpeechModel): boolean {
    if (!hardware) return true;
    const own = prefs.graphics && useGraphics() && hardware.vram > GB;
    return own ? m.size * 1.3 < hardware.vram : !hardware.ram || m.size * 2 < hardware.ram;
  }
  /** The best model that is faster than listening and fits into memory, else the smallest. */
  let tip = $derived(convert.models.find((m) => minutes(m) <= 60 && fits(m)) ?? convert.models.at(-1));

  const times = (n: number) => formatNumber(n < 10 ? Math.round(n * 10) / 10 : Math.round(n));
  let measured = $derived.by(() => {
    if (!hardware || hardware.unified) return '';
    const processor = t('checkProcessor', { n: times(prefs.speed) });
    if (prefs.graphics === null) return `${processor} ${t('checkCardNone')}`;
    if (!prefs.graphics) return `${processor} ${t('checkCardFailed')}`;
    return `${t('checkCard', { name: prefs.card ?? '', n: times(prefs.graphics) })} ${processor}`;
  });

  onMount(() => {
    api.hardware().then((h) => (hardware = h), onerror);
    const listening = listen<number>('trial', (e) => (loaded = e.payload));
    return () => {
      if (running) void api.convertStop();
      void listening.then((stop) => stop());
    };
  });

  async function start() {
    running = true;
    loaded = 0;
    failed = '';
    try {
      ({ speed: prefs.speed, graphics: prefs.graphics, card: prefs.card } = await api.trial());
      keep();
    } catch (e) {
      const { name, message } = e as { name?: string; message?: string };
      if (name === 'busy') failed = t('checkBusy');
      else if (name !== 'cancelled') failed = explain(name ?? '', message ?? String(e));
    } finally {
      running = false;
    }
  }

  function use(m: SpeechModel) {
    prefs.model = m.id;
    keep();
  }
</script>

<div class="page">
  <header>
    <h1>{t('checkTitle')}</h1>
    <p>{facts}</p>
  </header>

  <section>
    <h2>{t('checkSpeech')}</h2>
    {#if running}
      <p role="status">{loaded < 1 ? t('checkLoading', { n: Math.round(loaded * 100) }) : t('checkRunning')}</p>
      <div class="bar"><div style:width="{loaded * 100}%"></div></div>
      <button class="button" onclick={() => api.convertStop().catch(onerror)}>{t('cancel')}</button>
    {:else}
      {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
      {#if prefs.speed}
        <p>{t('checkWorks')}</p>
        <ul>
          {#each convert.models as m (m.id)}
            <li>
              <span class="name">{t(`model_${m.id}`)}{#if m === tip}<small>{t('checkTip')}</small>{/if}<span class="size">{formatSize(m.size)}, {t(m.here ? 'checkHere' : 'convertMissing')}</span></span>
              <b>{duration(m)}</b>
              <button class="button small" aria-pressed={convert.model === m} onclick={() => use(m)}>{t(convert.model === m ? 'checkUsed' : 'checkUse')}</button>
            </li>
          {/each}
        </ul>
        {#if convert.model && !convert.model.here}<p>{t('checkLater', { size: formatSize(convert.model.size) })}</p>{/if}
        {#if tip && minutes(tip) > 60}<p>{t('checkSlow')}</p>{/if}
        <p class="mute">{t('checkRough')} {measured}</p>
        {#if prefs.graphics}
          <label>
            {t('checkOn')}
            <select value={prefs.processor ? 'processor' : 'auto'} onchange={(e) => { prefs.processor = e.currentTarget.value === 'processor'; keep(); }}>
              <option value="auto">{t('checkOnAuto', { name: t(prefs.graphics > prefs.speed ? 'checkOnCard' : 'checkOnProcessor') })}</option>
              <option value="processor">{t('checkOnlyProcessor')}</option>
            </select>
          </label>
        {/if}
        <button class="button" onclick={start}>{t('checkAgain')}</button>
      {:else}
        <p>{t('checkOffer')}</p>
        <button class="button primary" onclick={start}>{t('checkStart')}</button>
      {/if}
    {/if}
  </section>

  <section>
    <h2>{t('checkAi')}</h2>
    {#if ai}<p>{t(ai)}</p>{/if}
    <p class="mute">{t('checkAiCloud')}</p>
    {#if onsetup}<button class="button" onclick={onsetup}>{t('aiSetup')}</button>{/if}
  </section>

  {#if onnext}
    <footer><button class={['button', { primary: prefs.speed }]} onclick={onnext}>{t(prefs.speed ? 'checkNext' : 'checkSkip')}</button></footer>
  {/if}
</div>

<style>
  .page { flex: 1; display: flex; flex-direction: column; gap: 20px; overflow: auto; padding: 32px 40px 40px; }
  .page > * { flex: none; width: 100%; max-width: 680px; margin: 0 auto; }
  h1 { margin: 0; font-size: 24px; line-height: 1.25; font-weight: 650; }
  h2 { margin: 0; font-size: 16px; font-weight: 650; }
  p { margin: 0; }
  header p { min-height: 20px; margin-top: 4px; }
  header p, .mute { color: var(--mute); }
  .mute { font-size: 13px; }
  section { display: flex; flex-direction: column; align-items: flex-start; gap: 12px; padding: 20px; border: 1px solid var(--line); border-radius: 14px; background: var(--pane); }
  .failed { color: var(--accent); overflow-wrap: anywhere; }
  .bar { width: 100%; height: 6px; border-radius: 3px; background: var(--selected); overflow: hidden; }
  .bar div { height: 6px; background: var(--accent); }
  ul { width: 100%; margin: 0; padding: 0; list-style: none; }
  li { display: flex; align-items: center; gap: 14px; min-height: 58px; border-top: 1px solid var(--line); }
  .name { flex: 1; }
  .size { display: block; color: var(--mute); font-size: 12px; }
  li b { font-variant-numeric: tabular-nums; }
  li .button { min-width: 104px; }
  label { display: flex; align-items: center; gap: 10px; }
  select { height: 34px; }
  small { margin-left: 10px; padding: 2px 8px; border-radius: 6px; background: var(--wash); color: var(--accent); font-size: 12px; }
  footer { display: flex; justify-content: flex-end; }
</style>
