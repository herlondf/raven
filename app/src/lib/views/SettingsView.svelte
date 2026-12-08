<script lang="ts">
  import { store } from "$lib/store.svelte";
  import { api, pickJson } from "$lib/api";
  import type { ImportReport } from "$lib/types";
  import Icon from "$lib/components/Icon.svelte";
  import { ui, type ThemeChoice } from "$lib/ui.svelte";

  const themes: [ThemeChoice, string, string][] = [
    ["system", "Sistema", "desktop"],
    ["dark", "Escuro", "moon"],
    ["light", "Claro", "sun"],
    ["contrast", "Alto contraste", "eye"],
  ];

  let port = $state(store.mcp?.port ?? 7717);
  let showToken = $state(false);
  let report = $state<ImportReport | null>(null);
  let copied = $state("");

  const mcp = $derived(store.mcp);
  const claudeCmd = $derived(
    mcp?.url
      ? `claude mcp add --transport http raven ${mcp.url} --header "Authorization: Bearer ${mcp.token}"`
      : "",
  );
  const masked = $derived(mcp ? (showToken && !store.recording ? mcp.token : "•".repeat(16)) : "");

  async function setMcp(enabled: boolean, newToken = false) {
    const info = await store.attempt(() => api.setMcp(enabled, Number(port), newToken));
    if (info) {
      store.mcp = info;
      if (info.error) store.toast("error", info.error);
    }
  }

  async function copy(text: string, what: string) {
    await navigator.clipboard.writeText(text);
    copied = what;
    setTimeout(() => (copied = ""), 1400);
  }

  async function importFile() {
    const file = await pickJson("Escolher JSON exportado do Postman");
    if (!file) return;
    const r = await store.attempt(() => api.importPostman(file, ""));
    if (r) {
      report = r;
      store.toast("ok", r.kind === "collection" ? `Collection "${r.name}" importada` : `Ambiente "${r.target}" importado`);
    }
  }
</script>

<div class="view" data-testid="settings-view">
  <header class="view-head"><h2>Ajustes</h2></header>
  <div class="body">
    <section class="card" data-testid="settings-appearance">
      <h3>Aparência</h3>
      <p class="hint">Vale só nesta máquina.</p>
      <div class="prefs">
        <span class="label">Tema</span>
        <div class="segmented" role="radiogroup" aria-label="Tema">
          {#each themes as [id, label, icon] (id)}
            <button role="radio" aria-checked={ui.theme === id} onclick={() => (ui.theme = id)} data-testid="theme-{id}"><Icon name={icon} size={14} />{label}</button>
          {/each}
        </div>
        <span class="label">Densidade</span>
        <div class="segmented" role="radiogroup" aria-label="Densidade">
          <button role="radio" aria-checked={ui.density === "comfortable"} onclick={() => (ui.density = "comfortable")}>Confortável</button>
          <button role="radio" aria-checked={ui.density === "compact"} onclick={() => (ui.density = "compact")}>Compacta</button>
        </div>
        <span class="label">Resposta</span>
        <div class="segmented" role="radiogroup" aria-label="Onde fica a resposta">
          <button role="radio" aria-checked={ui.layout === "columns"} onclick={() => (ui.layout = "columns")}><Icon name="split-h" size={14} />Ao lado</button>
          <button role="radio" aria-checked={ui.layout === "rows"} onclick={() => (ui.layout = "rows")}><Icon name="split-v" size={14} />Embaixo</button>
        </div>
        <span class="label">Zoom</span>
        <div class="inline">
          <button class="btn icon-btn" onclick={() => ui.zoomOut()} aria-label="Diminuir o zoom" title="Ctrl+-">−</button>
          <span class="zoom mono">{Math.round(ui.zoom * 100)}%</span>
          <button class="btn icon-btn" onclick={() => ui.zoomIn()} aria-label="Aumentar o zoom" title="Ctrl+=">+</button>
          {#if ui.zoom !== 1}<button class="btn ghost" onclick={() => ui.zoomReset()}>100%</button>{/if}
        </div>
      </div>
    </section>

    <section class="card">
      <h3>Importar do Postman</h3>
      <p class="hint">Collection (v2.1) ou ambiente exportado em JSON. O que não tiver equivalente aparece como aviso.</p>
      <button class="btn primary" onclick={importFile} data-testid="import-postman">Escolher arquivo…</button>
      {#if report}
        <div class="report" data-testid="import-report">
          <p>
            {#if report.kind === "collection"}
              <strong>{report.name}</strong> em <code>{report.target}</code>: {report.requests} requisições,
              {report.folders} pastas, {report.variables} variáveis.
            {:else}
              Ambiente <strong>{report.target}</strong>: {report.variables} variáveis.
            {/if}
          </p>
          {#if report.warnings.length}
            <ul class="warnings">
              {#each report.warnings as w, i (i)}<li>{w}</li>{/each}
            </ul>
          {/if}
        </div>
      {/if}
    </section>

    <section class="card">
      <h3>Controle por IA (MCP)</h3>
      <p class="hint">
        Deixa uma IA (Claude, por exemplo) abrir, editar e disparar requisições neste app. Tudo que ela faz aparece na
        tela. Escuta só em 127.0.0.1 e exige o token abaixo, que muda a cada vez que o app abre.
      </p>
      <div class="row">
        <label class="check">
          <input type="checkbox" checked={mcp?.enabled} onchange={(e) => setMcp((e.currentTarget as HTMLInputElement).checked)} data-testid="mcp-enabled" />
          Ligado
        </label>
        <label class="inline">Porta <input class="field port" type="number" min="1" max="65535" bind:value={port} data-testid="mcp-port" /></label>
        {#if mcp?.enabled}<button class="btn" onclick={() => setMcp(true)} data-testid="mcp-apply">Aplicar porta</button>{/if}
        <span class="pill" class:on={mcp?.running} data-testid="mcp-state">{mcp?.running ? "rodando" : "parado"}</span>
      </div>
      {#if mcp?.running && mcp.url}
        <dl data-sensitive>
          <dt>Endereço</dt>
          <dd><code data-testid="mcp-url">{mcp.url}</code></dd>
          <dt>Token</dt>
          <dd class="token">
            <code data-testid="mcp-token">{masked}</code>
            {#if !store.recording}
              <button class="link" onclick={() => (showToken = !showToken)}>{showToken ? "esconder" : "mostrar"}</button>
              <button class="link" onclick={() => copy(mcp.token, "token")} data-testid="mcp-copy-token">{copied === "token" ? "copiado" : "copiar"}</button>
            {/if}
            <button class="link" onclick={() => setMcp(true, true)} data-testid="mcp-new-token">gerar outro</button>
          </dd>
        </dl>
        {#if !store.recording}
          <p class="hint">Para o Claude Code, rode no terminal:</p>
          <div class="cmd">
            <code class="mono">claude mcp add --transport http raven {mcp.url} --header "Authorization: Bearer …"</code>
            <button class="btn" onclick={() => copy(claudeCmd, "cmd")} data-testid="mcp-copy-command">{copied === "cmd" ? "Copiado" : "Copiar comando"}</button>
          </div>
        {/if}
      {/if}
    </section>

    <section class="card">
      <h3>Modo gravação</h3>
      <p class="hint">
        Para gravar vídeo: borra tokens, segredos, corpos e caminhos da máquina, e não mostra notificações do sistema. No Windows,
        abrir o app com <code>--recording</code> liga a porta de debug do WebView2 (Playwright via
        <code>connectOverCDP</code>).
      </p>
      <label class="check">
        <input type="checkbox" checked={store.recording} onchange={(e) => api.setRecording((e.currentTarget as HTMLInputElement).checked)} data-testid="recording-toggle" />
        Ligado
      </label>
    </section>

    <section class="card">
      <h3>Workspace</h3>
      <p class="hint mono" data-sensitive data-testid="workspace-root">{store.workspace?.root}</p>
      <button class="btn" onclick={() => api.closeWorkspace()} data-testid="workspace-switch">Trocar de workspace</button>
    </section>
  </div>
</div>

<style>
  .body {
    overflow: auto;
    padding: 0 16px 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 860px;
  }

  .card {
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 14px 16px;
    background: var(--surface);
  }

  h3 {
    margin: 0 0 6px;
    font-size: 15px;
  }

  .prefs {
    display: grid;
    grid-template-columns: 90px 1fr;
    align-items: center;
    gap: 10px 14px;
    margin-top: 12px;
  }

  .prefs .label {
    color: var(--muted);
    font-size: 12.5px;
  }

  .prefs .segmented {
    justify-self: start;
  }

  .prefs .segmented button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .icon-btn {
    width: 30px;
    padding: 0;
    justify-content: center;
    font-size: 15px;
  }

  .zoom {
    min-width: 4ch;
    text-align: center;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }

  .inline {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  dl {
    display: grid;
    grid-template-columns: 90px 1fr;
    gap: 6px 12px;
    margin: 14px 0 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
  }

  .token {
    display: flex;
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
  }

  .cmd {
    display: flex;
    gap: 10px;
    align-items: center;
  }

  .cmd code {
    flex: 1;
    background: var(--surface-2);
    padding: 8px 10px;
    border-radius: var(--radius);
    font-size: 12px;
    word-break: break-all;
  }

  .report {
    margin-top: 12px;
  }

  .warnings {
    margin: 6px 0 0;
    padding-left: 18px;
    color: var(--client-error);
    font-size: 13px;
  }

  .link {
    border: 0;
    background: none;
    color: var(--accent);
    padding: 0;
    font-size: 13px;
  }

  code {
    font-family: var(--mono);
    font-size: 12.5px;
  }
</style>
