<script lang="ts">
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { formatClock, methodColor, prettyJson } from "$lib/format";

  let port = $state<number | null>(null);
  let selected = $state<number | null>(null);
  const w = $derived(store.webhook);
  const ev = $derived(store.webhookEvents.find((e) => e.id === selected) ?? store.webhookEvents[0] ?? null);

  $effect(() => {
    api.webhookEvents().then((list) => {
      if (list.length && !store.webhookEvents.length) store.webhookEvents = list;
    });
  });

  async function start() {
    const s = await store.attempt(() => api.startWebhook(port));
    if (s) store.webhook = s;
  }

  async function clear() {
    await api.clearWebhookEvents();
    store.webhookEvents = [];
  }
</script>

<div class="view" data-testid="webhook-view">
  <header class="view-head">
    <h2>Webhooks</h2>
    <span class="pill" class:on={w?.running} data-testid="webhook-state">{w?.running ? t("ouvindo") : t("desligado")}</span>
    {#if w?.url}<code class="url" data-testid="webhook-url">{w.url}</code>{/if}
    <span class="spacer"></span>
    {#if store.webhookEvents.length}<button class="btn" onclick={clear} data-testid="webhook-clear">{t("Limpar")}</button>{/if}
    {#if w?.running}
      <button class="btn" onclick={() => store.attempt(() => api.stopWebhook())} data-testid="webhook-stop">{t("Desligar")}</button>
    {:else}
      <input class="field port" type="number" min="0" max="65535" placeholder={t("porta")} bind:value={port} data-testid="webhook-port" />
      <button class="btn primary" onclick={start} data-testid="webhook-start">{t("Ligar")}</button>
    {/if}
  </header>
  <div class="layout">
    <ul class="list" data-testid="webhook-events">
      {#each store.webhookEvents as e (e.id)}
        <li>
          <button class:selected={ev?.id === e.id} onclick={() => (selected = e.id)} data-testid="webhook-event-{e.id}">
            <span class="method" style:color={methodColor(e.method)}>{e.method}</span>
            <span class="mono path">{e.path}</span>
            <span class="muted">{formatClock(e.ts)}</span>
          </button>
        </li>
      {:else}
        <li class="empty">
          {t("Aceita qualquer método e caminho e mostra o que chegou. Serviço de fora (GitHub, Stripe) não alcança o localhost: use um túnel")}
          (<code>cloudflared</code>, <code>ngrok</code>).
        </li>
      {/each}
    </ul>
    {#if ev}
      <section class="detail" data-sensitive data-testid="webhook-detail">
        <p class="mono"><strong>{ev.method}</strong> {ev.path}{ev.query ? `?${ev.query}` : ""}</p>
        <table class="tbl">
          <tbody>
            {#each ev.headers as h, i (i)}<tr><th>{h.name}</th><td class="mono">{h.value}</td></tr>{/each}
          </tbody>
        </table>
        <pre class="mono">{prettyJson(ev.body) || t("(sem corpo)")}</pre>
      </section>
    {/if}
  </div>
</div>

<style>
  .layout {
    display: grid;
    grid-template-columns: minmax(260px, 1fr) 2fr;
    gap: 16px;
    padding: 0 16px 16px;
    min-height: 0;
    flex: 1;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: auto;
  }

  .list button {
    width: 100%;
    display: grid;
    grid-template-columns: 56px 1fr auto;
    gap: 6px;
    border: 0;
    background: none;
    text-align: left;
    padding: 6px 8px;
    border-radius: var(--radius);
  }

  .list button.selected {
    background: var(--surface-2);
  }

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .method {
    font-family: var(--mono);
    font-size: 11px;
    font-weight: 600;
  }

  .detail {
    overflow: auto;
  }

  pre {
    white-space: pre-wrap;
    word-break: break-word;
    background: var(--surface-2);
    padding: 10px;
    border-radius: var(--radius);
    user-select: text;
  }
</style>
