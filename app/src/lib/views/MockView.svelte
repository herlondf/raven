<script lang="ts">
  import EmptyState from "$lib/components/EmptyState.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { formatClock, methodColor, statusClass } from "$lib/format";

  let port = $state<number | null>(null);
  const m = $derived(store.mock);

  async function start() {
    const s = await store.attempt(() => api.startMock(port));
    if (s) store.mock = s;
  }
</script>

<div class="view" data-testid="mock-view">
  <header class="view-head">
    <h2>Mock server</h2>
    <span class="pill" class:on={m?.running} data-testid="mock-state">{m?.running ? t("ligado") : t("desligado")}</span>
    {#if m?.url}<code class="url" data-testid="mock-url">{m.url}</code>{/if}
    <span class="spacer"></span>
    {#if m?.running}
      <button class="btn" onclick={() => store.attempt(() => api.stopMock())} data-testid="mock-stop">{t("Desligar")}</button>
    {:else}
      <input class="field port" type="number" min="0" max="65535" placeholder={t("porta")} bind:value={port} data-testid="mock-port" />
      <button class="btn primary" onclick={start} data-testid="mock-start">{t("Ligar")}</button>
    {/if}
  </header>
  <div class="body">
    <p class="hint">
      {t("Responde com os exemplos salvos nas requisições. A rota vem da URL sem o host:")} <code>{"{{base_url}}"}/users/:id</code>
      {t("vira")} <code>/users/*</code>. {t("Só escuta em 127.0.0.1 e para quando o app fecha.")}
    </p>
    <h3>{t("Rotas ({n})", { n: m?.routes.length ?? 0 })}</h3>
    {#if m?.routes.length}
      <table class="tbl" data-testid="mock-routes">
        <tbody>
          {#each m.routes as r, i (i)}
            <tr>
              <td class="method" style:color={methodColor(r.method)}>{r.method}</td>
              <td class="mono">{r.pattern}</td>
              <td>{r.examples.join(", ")}</td>
              <td><button class="link" onclick={() => store.openRequest(r.path)}>{r.path}</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <EmptyState compact icon="mock" title={t("Nenhuma rota ainda")}>
        {t("Envie uma requisição e use “Salvar como exemplo” na resposta: o mock passa a responder com ela.")}
      </EmptyState>
    {/if}
    <h3>{t("Chamadas recebidas")}</h3>
    {#if store.mockHits.length}
      <table class="tbl" data-testid="mock-hits">
        <tbody>
          {#each store.mockHits as h, i (i)}
            <tr>
              <td class="muted">{formatClock(h.ts)}</td>
              <td class="method" style:color={methodColor(h.method)}>{h.method}</td>
              <td class="mono">{h.path}</td>
              <td class="status {statusClass(h.status)}">{h.status}</td>
              <td class="muted">{h.example ? t("exemplo \"{name}\"", { name: h.example }) : t("sem exemplo")}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <EmptyState compact icon="clock" title={t("Nenhuma chamada recebida")}>
        {t("Aponte")} <code>{"{{base_url}}"}</code> {t("para o endereço do mock e envie.")}
      </EmptyState>
    {/if}
  </div>
</div>
