<script lang="ts">
  import { ai } from './ai.svelte';
  import * as api from './api';
  import type { Kind, Service, Services } from './api';
  import { t } from './i18n';

  let { onerror }: { onerror: (error: unknown) => void } = $props();

  const vendors: [Kind, string][] = [
    ['anthropic', 'Anthropic'],
    ['openai', 'OpenAI'],
    ['mistral', 'Mistral'],
    ['xai', 'Grok (xAI)'],
  ];
  let models = $state<Record<string, string[]>>({});
  let loading = $state<string | null>(null);
  let local = $state({ name: '', url: '', key: '' });
  let vendor = $state<Kind>('anthropic');
  let cloudKey = $state('');

  const place = (s: Service) => t(s.private ? 'aiPrivate' : s.kind === 'local' ? 'aiPublic' : 'aiCloud');

  const options = (s: Service) => models[s.id] ?? (s.model ? [s.model] : []);

  async function change(action: Promise<Services>) {
    try {
      ai.take(await action);
    } catch (e) {
      onerror(e);
    }
  }

  async function load(id: string) {
    loading = id;
    try {
      models[id] = await api.aiModels(id);
    } catch (e) {
      onerror(e);
    } finally {
      loading = null;
    }
  }

  async function add(kind: Kind, name: string, url: string, key: string): Promise<boolean> {
    loading = kind === 'local' ? 'local' : 'cloud';
    try {
      const added = await api.aiAddService(kind, name, url, key);
      models[added.id] = added.models;
      ai.take(added);
      return true;
    } catch (e) {
      onerror(e);
      return false;
    } finally {
      loading = null;
    }
  }

  async function addLocal(e: SubmitEvent) {
    e.preventDefault();
    if (await add('local', local.name.trim() || t('aiLocalTitle'), local.url, local.key)) local = { name: '', url: '', key: '' };
  }

  async function addCloud(e: SubmitEvent) {
    e.preventDefault();
    const name = vendors.find(([kind]) => kind === vendor)![1];
    if (await add(vendor, name, '', cloudKey)) cloudKey = '';
  }
</script>

<div class="page">
  <header>
    <h1>{t('aiServices')}</h1>
    <p>{t('aiIntro')}</p>
  </header>
  <section aria-label={t('aiServices')} class="list">
    {#each ai.services as service (service.id)}
      <div class="service">
        <span class="name"><b>{service.name}</b><small>{place(service)}{#if service.url}, {service.url}{/if}</small></span>
        {#if options(service).length}
          <select aria-label={t('aiModel', { name: service.name })} value={service.model} onchange={(e) => change(api.aiSetModel(service.id, e.currentTarget.value))}>
            {#if !service.model}<option value="" disabled>{t('aiModelPick')}</option>{/if}
            {#each options(service) as model (model)}<option value={model}>{model}</option>{/each}
          </select>
        {/if}
        {#if !models[service.id]}
          <button class="button small" disabled={loading !== null} onclick={() => load(service.id)}>{t(loading === service.id ? 'aiModelsLoading' : 'aiModelsLoad')}</button>
        {/if}
        <button class="button small" aria-pressed={service.id === ai.current} onclick={() => change(api.aiUseService(service.id))}>{t(service.id === ai.current ? 'aiUsed' : 'aiUse')}</button>
        <button class="button small quiet" aria-label={t('aiRemoveName', { name: service.name })} onclick={() => change(api.aiRemoveService(service.id))}>{t('aiRemove')}</button>
      </div>
    {:else}
      <p class="none">{t('aiNone')}</p>
    {/each}
  </section>
  <div class="forms">
    <form onsubmit={addLocal}>
      <h2>{t('aiLocalTitle')}</h2>
      <label>{t('aiName')}<input bind:value={local.name} placeholder={t('aiNameHint')} /></label>
      <label>{t('aiUrl')}<input bind:value={local.url} placeholder="http://localhost:11434/v1" autocapitalize="off" autocorrect="off" spellcheck="false" required /></label>
      <label>{t('aiKeyOptional')}<input type="password" bind:value={local.key} autocomplete="off" /></label>
      <p>{t('aiLocalNote')}</p>
      <button class="button primary" disabled={loading !== null || !local.url.trim()}>{t(loading === 'local' ? 'aiChecking' : 'aiAddLocal')}</button>
    </form>
    <form onsubmit={addCloud}>
      <h2>{t('aiCloudTitle')}</h2>
      <label>{t('aiVendor')}<select bind:value={vendor}>{#each vendors as [kind, name] (kind)}<option value={kind}>{name}</option>{/each}</select></label>
      <label>{t('aiApiKey')}<input type="password" bind:value={cloudKey} autocomplete="off" required /></label>
      <p>{t('aiCloudNote')}</p>
      <button class="button primary" disabled={loading !== null || !cloudKey.trim()}>{t(loading === 'cloud' ? 'aiChecking' : 'aiAddCloud')}</button>
    </form>
  </div>
</div>

<style>
  .page { flex: 1; display: flex; flex-direction: column; gap: 24px; overflow: auto; padding: 26px 40px 40px; }
  .page > * { width: 100%; max-width: 900px; margin: 0 auto; }
  h1 { margin: 0; font-size: 24px; line-height: 1.25; font-weight: 650; }
  h2 { margin: 0; font-size: 16px; }
  header p { margin: 4px 0 0; color: var(--mute); }
  .list, form { border: 1px solid var(--line); border-radius: 14px; background: var(--pane); }
  .service { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; padding: 14px 20px; }
  .service + .service { border-top: 1px solid var(--line); }
  .name { flex: 1 1 220px; min-width: 0; }
  .name b, .name small { display: block; overflow-wrap: anywhere; }
  .name b { font-weight: 600; }
  small, .none, form p { font-size: 13px; color: var(--mute); }
  .none { margin: 0; padding: 18px 20px; }
  .service select { height: 30px; max-width: 260px; font-size: 13px; }
  .forms { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 20px; }
  form { display: flex; flex-direction: column; gap: 14px; padding: 20px; }
  form p { margin: 0; }
  form label { display: flex; flex-direction: column; gap: 5px; font-size: 13px; color: var(--mute); }
  form input, form select { width: 100%; height: 38px; color: var(--ink); font-size: 14px; }
  form input { padding: 0 11px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); }
  form .button { align-self: flex-start; }
</style>
