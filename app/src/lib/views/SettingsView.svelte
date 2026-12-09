<script lang="ts">
  import AccountCard from "$lib/components/AccountCard.svelte";
  import AiSettings from "$lib/components/AiSettings.svelte";
  import { i18n, t } from "$lib/i18n.svelte";
  import { store } from "$lib/store.svelte";
  import { pickAnyFile, api, pickFolder, pickImport } from "$lib/api";
  import type { Cookie, ImportReport, NetworkConfig } from "$lib/types";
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
  const report = $derived(store.lastImport);
  let copied = $state("");

  // Rede e cookies do workspace.
  let net = $state<NetworkConfig | null>(null);
  let netSaved = $state("");
  let cookies = $state<Cookie[]>([]);
  const netDirty = $derived(net !== null && JSON.stringify(net) !== netSaved);

  async function loadNet() {
    if (!store.workspace) return;
    // O núcleo omite o que é padrão; completa aqui.
    const r: Partial<NetworkConfig> | null = await api.networkConfig().catch(() => null);
    net = r && { proxy: "", verify_tls: true, ca_cert: "", timeout_ms: 60000, cookies: true, certificates: [], ...r };
    netSaved = JSON.stringify(net);
  }
  async function loadCookies() {
    cookies = store.workspace ? await api.cookies().catch(() => []) : [];
  }
  $effect(() => {
    void store.workspace?.root;
    loadNet();
  });
  $effect(() => {
    void store.workspace?.root;
    void store.cookieVersion;
    loadCookies();
  });

  /** Escolhe um arquivo; dentro do workspace vira caminho relativo. */
  async function pickPem(title: string): Promise<string | null> {
    const f = await pickAnyFile(title);
    if (!f) return null;
    const root = store.workspace?.root ?? "";
    const sep = root.includes("\\") && !root.includes("/") ? "\\" : "/";
    return root && f.startsWith(root + sep) ? f.slice(root.length + 1).replaceAll("\\", "/") : f;
  }

  async function saveNet() {
    if (!net) return;
    const n = $state.snapshot(net);
    const ok = await store.attempt(async () => {
      await api.setNetworkConfig(n);
      return true;
    }, t("Rede salva"));
    if (ok) netSaved = JSON.stringify(n);
  }

  async function delCookie(c: Cookie | null) {
    const n = await store.attempt(() => api.deleteCookies(c?.domain ?? null, c?.name ?? null));
    if (n !== undefined) store.toast("ok", c ? t("Cookie {name} apagado", { name: c.name }) : t("{n} cookie(s) apagado(s)", { n }));
    loadCookies();
  }

  function expires(c: Cookie) {
    if (!c.expires) return t("sessão");
    return new Date(c.expires * 1000).toLocaleString(i18n.locale);
  }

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
    const file = await pickImport(t("Importar: Postman, OpenAPI, Insomnia ou HAR"));
    if (file) await store.importInto(file);
  }

  async function importBruno() {
    const dir = await pickFolder(t("Pasta da collection do Bruno (com bruno.json)"));
    if (dir) await store.importInto(dir);
  }

  // Abrir os Ajustes numa seção (ex.: "ai" vindo do assistente).
  $effect(() => {
    const f = store.settingsFocus;
    if (!f) return;
    store.settingsFocus = null;
    requestAnimationFrame(() => document.getElementById(`settings-${f}`)?.scrollIntoView({ block: "start", behavior: "smooth" }));
  });
</script>

<div class="view" data-testid="settings-view">
  <header class="view-head"><h2>{t("Ajustes")}</h2></header>
  <div class="body">
    <section class="card" id="settings-account" data-testid="settings-account">
      <h3>{t("Conta e sincronização")}</h3>
      <AccountCard />
    </section>

    <section class="card" data-testid="settings-appearance">
      <h3>{t("Aparência")}</h3>
      <p class="hint">{t("Vale só nesta máquina.")}</p>
      <div class="prefs">
        <span class="label">{t("Tema")}</span>
        <div class="segmented" role="radiogroup" aria-label={t("Tema")}>
          {#each themes as [id, label, icon] (id)}
            <button role="radio" aria-checked={ui.theme === id} onclick={() => (ui.theme = id)} data-testid="theme-{id}"><Icon name={icon} size={14} />{t(label)}</button>
          {/each}
        </div>
        <span class="label">{t("Densidade")}</span>
        <div class="segmented" role="radiogroup" aria-label={t("Densidade")}>
          <button role="radio" aria-checked={ui.density === "comfortable"} onclick={() => (ui.density = "comfortable")}>{t("Confortável")}</button>
          <button role="radio" aria-checked={ui.density === "compact"} onclick={() => (ui.density = "compact")}>{t("Compacta")}</button>
        </div>
        <span class="label">{t("Resposta")}</span>
        <div class="segmented" role="radiogroup" aria-label={t("Onde fica a resposta")}>
          <button role="radio" aria-checked={ui.layout === "columns"} onclick={() => (ui.layout = "columns")}><Icon name="split-h" size={14} />{t("Ao lado")}</button>
          <button role="radio" aria-checked={ui.layout === "rows"} onclick={() => (ui.layout = "rows")}><Icon name="split-v" size={14} />{t("Embaixo")}</button>
        </div>
        <span class="label">Zoom</span>
        <div class="inline">
          <button class="btn icon-btn" onclick={() => ui.zoomOut()} aria-label={t("Diminuir o zoom")} title="Ctrl+-">−</button>
          <span class="zoom mono">{Math.round(ui.zoom * 100)}%</span>
          <button class="btn icon-btn" onclick={() => ui.zoomIn()} aria-label={t("Aumentar o zoom")} title="Ctrl+=">+</button>
          {#if ui.zoom !== 1}<button class="btn ghost" onclick={() => ui.zoomReset()}>100%</button>{/if}
        </div>
        <span class="label">{t("Idioma")}</span>
        <div class="segmented" role="radiogroup" aria-label={t("Idioma")} data-testid="lang">
          <button role="radio" aria-checked={i18n.choice === "system"} onclick={() => i18n.set("system")} data-testid="lang-system"><Icon name="desktop" size={14} />{t("Sistema")}</button>
          <button role="radio" aria-checked={i18n.choice === "pt"} onclick={() => i18n.set("pt")} data-testid="lang-pt">Português</button>
          <button role="radio" aria-checked={i18n.choice === "en"} onclick={() => i18n.set("en")} data-testid="lang-en">English</button>
        </div>
      </div>
    </section>

    {#if store.workspace && net}
      <section class="card" data-testid="settings-network">
        <h3>{t("Rede")}</h3>
        <p class="hint">{t("Vale para todas as requisições deste workspace (fica no raven.yaml). A aba Ajustes da requisição pode mudar timeout, redirecionamento e TLS.")}</p>
        <div class="prefs">
          <label class="label" for="net-proxy">Proxy</label>
          <input id="net-proxy" class="field mono" bind:value={net.proxy} placeholder={t("http://proxy:3128 ou socks5://127.0.0.1:1080")} spellcheck="false" data-testid="net-proxy" />
          <label class="label" for="net-timeout">Timeout</label>
          <div class="inline"><input id="net-timeout" class="field mono num" type="number" min="1000" step="1000" bind:value={net.timeout_ms} data-testid="net-timeout" /><span class="muted">ms</span></div>
          <label class="label" for="net-ca">{t("CA própria")}</label>
          <input id="net-ca" class="field mono" bind:value={net.ca_cert} placeholder={t("certs/ca.pem (PEM, relativo ao workspace)")} spellcheck="false" data-testid="net-ca" />
          <span class="label">TLS</span>
          <label class="check"><input type="checkbox" bind:checked={net.verify_tls} data-testid="net-verify" /> {t("Verificar certificados (desligue só para servidor de desenvolvimento)")}</label>
          <span class="label">Cookies</span>
          <label class="check"><input type="checkbox" bind:checked={net.cookies} data-testid="net-cookies" /> {t("Guardar os cookies que os servidores mandam e devolver nas próximas")}</label>
        </div>
        <h4 class="sub">{t("Certificados de cliente (mTLS)")}</h4>
        {#if net.certificates?.length}
          <div class="certs" data-testid="net-certs" data-sensitive>
            {#each net.certificates as c, i (i)}
              <div class="cert">
                <input class="field mono" bind:value={c.host} placeholder={t("api.exemplo.com ou *.exemplo.com:8443")} spellcheck="false" aria-label="Host" />
                <div class="file">
                  <input class="field mono" bind:value={c.cert} placeholder={t("certs/cliente.pem")} spellcheck="false" aria-label={t("Certificado (PEM)")} />
                  <button class="icon" title={t("Escolher certificado")} onclick={async () => { const p = await pickPem(t("Certificado do cliente (PEM)")); if (p && net?.certificates) net.certificates[i].cert = p; }}><Icon name="folder-open" size={14} /></button>
                </div>
                <div class="file">
                  <input class="field mono" bind:value={c.key} placeholder={t("chave (se não estiver no PEM)")} spellcheck="false" aria-label={t("Chave (PEM)")} />
                  <button class="icon" title={t("Escolher chave")} onclick={async () => { const p = await pickPem(t("Chave privada (PEM)")); if (p && net?.certificates) net.certificates[i].key = p; }}><Icon name="folder-open" size={14} /></button>
                </div>
                <button class="icon" title={t("Tirar")} onclick={() => net?.certificates?.splice(i, 1)}><Icon name="x" size={14} /></button>
              </div>
            {/each}
          </div>
        {/if}
        <button class="btn ghost" onclick={() => (net!.certificates ??= []).push({ host: "", cert: "", key: "" })} data-testid="net-cert-add"><Icon name="plus" size={14} />{t("Certificado")}</button>
        <p class="hint">{t("O certificado vai nas requisições para o host indicado. PEM; chave sem senha. Caminhos relativos ao workspace (não vão para o git se ficarem fora dele).")}</p>
        <div class="actions"><button class="btn primary" disabled={!netDirty} onclick={saveNet} data-testid="net-save">{t("Salvar rede")}</button></div>
      </section>

      <section class="card" data-testid="settings-cookies">
        <div class="card-head">
          <h3>Cookies</h3>
          <span class="muted small">{t("{n} guardado(s), só na memória: somem ao fechar o workspace", { n: cookies.length })}</span>
          <span class="spacer"></span>
          {#if cookies.length}<button class="btn ghost" onclick={() => delCookie(null)} data-testid="cookies-clear"><Icon name="trash" size={14} />{t("Apagar todos")}</button>{/if}
        </div>
        {#if cookies.length}
          <table class="tbl cookies" data-sensitive>
            <thead><tr><th>{t("Domínio")}</th><th>{t("Nome")}</th><th>{t("Valor")}</th><th>{t("Expira")}</th><th></th></tr></thead>
            <tbody>
              {#each cookies as c (c.domain + c.path + c.name)}
                <tr>
                  <td class="mono">{c.host_only ? "" : "."}{c.domain}{c.path !== "/" ? c.path : ""}</td>
                  <td class="mono">{c.name}{#if c.secure}<span class="tag">secure</span>{/if}{#if c.http_only}<span class="tag">httponly</span>{/if}</td>
                  <td class="mono val" title={c.value}>{c.value}</td>
                  <td class="muted">{expires(c)}</td>
                  <td><button class="icon" title={t("Apagar")} aria-label={t("Apagar cookie {name}", { name: c.name })} onclick={() => delCookie(c)}><Icon name="x" size={14} /></button></td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <p class="muted small">{t("Nenhum cookie. Quando um servidor mandar Set-Cookie, ele aparece aqui e volta sozinho nas próximas requisições.")}</p>
        {/if}
      </section>
    {/if}

    <section class="card">
      <h3>{t("Importar e exportar")}</h3>
      <p class="hint">
        {t("Postman (collection v2.1 ou ambiente), OpenAPI 3 e Swagger 2 (JSON ou YAML), Insomnia (v4 e v5), HAR do navegador e collections do Bruno. O formato é descoberto sozinho; o que não tiver equivalente aparece como aviso.")}
      </p>
      <div class="row-btns">
        <button class="btn primary" onclick={importFile} data-testid="import-postman"><Icon name="import" size={14} />{t("Arquivo…")}</button>
        <button class="btn" onclick={importBruno} data-testid="import-bruno"><Icon name="folder-open" size={14} />{t("Pasta do Bruno…")}</button>
        <button class="btn" onclick={() => store.exportOpenapi("")} data-testid="export-openapi"><Icon name="export" size={14} />{t("Exportar OpenAPI…")}</button>
      </div>
      {#if report}
        <div class="report" data-testid="import-report">
          <p>
            {#if report.kind !== "environment"}
              <strong>{report.name}</strong> {t("em")} <code>{report.target}</code>: {t("{requests} requisições, {folders} pastas, {variables} variáveis.", { requests: report.requests, folders: report.folders, variables: report.variables })}
            {:else}
              {t("Ambiente")} <strong>{report.target}</strong>: {t("{variables} variáveis.", { variables: report.variables })}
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

    <section class="card" id="settings-ai" data-testid="settings-ai">
      <h3>{t("Inteligência artificial")}</h3>
      <AiSettings />
    </section>

    <section class="card">
      <h3>{t("Controle por IA (MCP)")}</h3>
      <p class="hint">
        {t("Deixa uma IA (Claude, por exemplo) abrir, editar e disparar requisições neste app. Tudo que ela faz aparece na tela. Escuta só em 127.0.0.1 e exige o token abaixo, que muda a cada vez que o app abre.")}
      </p>
      <div class="row">
        <label class="check">
          <input type="checkbox" checked={mcp?.enabled} onchange={(e) => setMcp((e.currentTarget as HTMLInputElement).checked)} data-testid="mcp-enabled" />
          {t("Ligado")}
        </label>
        <label class="inline">{t("Porta")} <input class="field port" type="number" min="1" max="65535" bind:value={port} data-testid="mcp-port" /></label>
        {#if mcp?.enabled}<button class="btn" onclick={() => setMcp(true)} data-testid="mcp-apply">{t("Aplicar porta")}</button>{/if}
        <span class="pill" class:on={mcp?.running} data-testid="mcp-state">{mcp?.running ? t("rodando") : t("parado")}</span>
      </div>
      {#if mcp?.running && mcp.url}
        <dl data-sensitive>
          <dt>{t("Endereço")}</dt>
          <dd><code data-testid="mcp-url">{mcp.url}</code></dd>
          <dt>Token</dt>
          <dd class="token">
            <code data-testid="mcp-token">{masked}</code>
            {#if !store.recording}
              <button class="link" onclick={() => (showToken = !showToken)}>{showToken ? t("esconder") : t("mostrar")}</button>
              <button class="link" onclick={() => copy(mcp.token, "token")} data-testid="mcp-copy-token">{copied === "token" ? t("copiado") : t("copiar")}</button>
            {/if}
            <button class="link" onclick={() => setMcp(true, true)} data-testid="mcp-new-token">{t("gerar outro")}</button>
          </dd>
        </dl>
        {#if !store.recording}
          <p class="hint">{t("Para o Claude Code, rode no terminal:")}</p>
          <div class="cmd">
            <code class="mono">claude mcp add --transport http raven {mcp.url} --header "Authorization: Bearer …"</code>
            <button class="btn" onclick={() => copy(claudeCmd, "cmd")} data-testid="mcp-copy-command">{copied === "cmd" ? t("Copiado") : t("Copiar comando")}</button>
          </div>
        {/if}
      {/if}
    </section>

    <section class="card">
      <h3>{t("Modo gravação")}</h3>
      <p class="hint">
        {t("Para gravar vídeo: borra tokens, segredos, corpos e caminhos da máquina, e não mostra notificações do sistema. No Windows, abrir o app com")}
        <code>--recording</code> {t("liga a porta de debug do WebView2 (Playwright via")}
        <code>connectOverCDP</code>).
      </p>
      <label class="check">
        <input type="checkbox" checked={store.recording} onchange={(e) => api.setRecording((e.currentTarget as HTMLInputElement).checked)} data-testid="recording-toggle" />
        {t("Ligado")}
      </label>
    </section>

    <section class="card">
      <h3>Workspace</h3>
      <p class="hint mono" data-sensitive data-testid="workspace-root">{store.workspace?.root}</p>
      <button class="btn" onclick={() => api.closeWorkspace()} data-testid="workspace-switch">{t("Trocar de workspace")}</button>
    </section>
  </div>
</div>

<style>
  .sub {
    margin: 16px 0 8px;
    font-size: 12px;
    color: var(--muted);
    font-weight: 600;
  }

  .certs {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 8px;
  }

  .cert {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr) minmax(0, 1.2fr) 28px;
    gap: 6px;
    align-items: center;
  }

  .file {
    display: flex;
    gap: 4px;
    min-width: 0;
  }

  .file input {
    flex: 1;
    min-width: 0;
  }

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

  .prefs .field {
    max-width: 460px;
  }

  .num {
    width: 120px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .actions {
    margin-top: 12px;
  }

  .row-btns {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .card-head {
    display: flex;
    align-items: baseline;
    gap: 10px;
    margin-bottom: 8px;
  }

  .card-head h3 {
    margin: 0;
  }

  .small {
    font-size: 12px;
  }

  .cookies td {
    font-size: 12.5px;
  }

  .cookies .val {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag {
    margin-left: 6px;
    padding: 0 5px;
    border-radius: 4px;
    font-size: 10.5px;
    color: var(--muted);
    background: var(--surface-3);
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
