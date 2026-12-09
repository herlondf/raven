<script lang="ts">
  // Conteúdo dos Ajustes: uma seção por vez (a janela escolhe qual, com a lista à esquerda).
  // Seções simples, sem cartões, como no Spider; tudo vale na hora (só a Rede tem "Salvar").
  import AccountCard from "$lib/components/AccountCard.svelte";
  import AiSettings from "$lib/components/AiSettings.svelte";
  import ShortcutsSettings from "$lib/components/ShortcutsSettings.svelte";
  import { i18n, t, type LangChoice } from "$lib/i18n.svelte";
  import { store } from "$lib/store.svelte";
  import { pickAnyFile, api, pickFolder, pickImport } from "$lib/api";
  import type { Cookie, NetworkConfig, RavenHome } from "$lib/types";
  import Icon from "$lib/components/Icon.svelte";
  import { ui, type ThemeChoice } from "$lib/ui.svelte";
  import type { SettingsSection } from "$lib/settings-window.svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { updater } from "$lib/update.svelte";

  let { section }: { section: SettingsSection } = $props();

  const themes: [ThemeChoice, string, string][] = [
    ["system", "Sistema", "desktop"],
    ["light", "Claro", "sun"],
    ["dark", "Escuro", "moon"],
    ["contrast", "Alto contraste", "eye"],
  ];

  let port = $state(store.mcp?.port ?? 7717);
  let showToken = $state(false);
  const report = $derived(store.lastImport);
  let copied = $state("");
  /** Zoom enquanto arrasta (só aplica ao soltar, para a tela não mudar debaixo do mouse). */
  let zoomDrag = $state<number | null>(null);
  let version = $state("");

  $effect(() => {
    getVersion().then((v) => (version = v)).catch(() => {});
  });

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

  // Pasta do Raven (onde os workspaces moram).
  let home = $state<RavenHome | null>(null);
  $effect(() => {
    if (section === "general") api.ravenHome().then((h) => (home = h)).catch(() => {});
  });
  async function changeHome() {
    const dir = await pickFolder(t("Pasta do Raven (onde ficam os workspaces)"));
    if (dir) home = await api.setRavenHome(dir);
  }
</script>

<div class="settings" data-testid="settings-view">
  {#if section === "general"}
    <section data-testid="settings-general">
      <h3>{t("Geral")}</h3>
      <div class="prefs">
        <span class="label">{t("Pasta do Raven")}</span>
        <div>
          <div class="inline">
            <code class="home-path" data-sensitive data-testid="raven-home-path">{home?.path ?? "…"}</code>
            <button class="btn" onclick={changeHome}>{t("Trocar…")}</button>
            {#if home && !home.default}<button class="btn ghost" onclick={async () => (home = await api.setRavenHome(null))}>{t("Voltar ao padrão")}</button>{/if}
          </div>
          <p class="hint">{t("Os workspaces novos e os importados ficam aqui, um por pasta. Trocar não move os que já existem.")}</p>
        </div>
        <label class="label" for="set-lang">{t("Idioma")}</label>
        <select
          id="set-lang"
          class="field lang"
          value={i18n.choice}
          onchange={(e) => i18n.set((e.currentTarget as HTMLSelectElement).value as LangChoice)}
          data-testid="lang"
        >
          <option value="system">{t("Sistema")}</option>
          <option value="en">English</option>
          <option value="pt">Português (Brasil)</option>
        </select>
        <span class="label">{t("Tema")}</span>
        <div class="segmented" role="radiogroup" aria-label={t("Tema")}>
          {#each themes as [id, label, icon] (id)}
            <button role="radio" aria-checked={ui.theme === id} onclick={() => (ui.theme = id)} data-testid="theme-{id}"><Icon name={icon} size={14} />{t(label)}</button>
          {/each}
        </div>
        <label class="label" for="set-zoom">Zoom</label>
        <div class="inline">
          <input
            id="set-zoom"
            class="zoom-range"
            type="range"
            min="70"
            max="160"
            step="5"
            value={zoomDrag ?? Math.round(ui.zoom * 100)}
            oninput={(e) => (zoomDrag = Number((e.currentTarget as HTMLInputElement).value))}
            onchange={(e) => {
              ui.setZoom(Number((e.currentTarget as HTMLInputElement).value));
              zoomDrag = null;
            }}
            data-testid="zoom-range"
          />
          <span class="zoom mono">{zoomDrag ?? Math.round(ui.zoom * 100)}%</span>
          <button class="btn ghost" disabled={ui.zoom === 1 && zoomDrag === null} onclick={() => ui.zoomReset()} data-testid="zoom-reset">{t("Restaurar zoom")}</button>
        </div>
      </div>
    </section>
  {:else if section === "appearance"}
    <section data-testid="settings-appearance">
      <h3>{t("Aparência")}</h3>
      <p class="hint">{t("Vale só nesta máquina.")}</p>
      <div class="prefs">
        <span class="label">{t("Cor de destaque")}</span>
        <div class="inline">
          <label class="check">
            <input type="checkbox" checked={ui.accent === "system"} onchange={(e) => (ui.accent = (e.currentTarget as HTMLInputElement).checked ? "system" : "raven")} data-testid="accent-system" />
            {t("Usar a cor de destaque do sistema")}
          </label>
          <span class="swatch" style:background="var(--accent)" aria-hidden="true"></span>
          {#if ui.accent === "system" && ui.systemAccent === ""}<span class="muted">{t("O sistema não informa uma cor; fica o carmim do Raven.")}</span>{/if}
        </div>
        <span class="label">{t("Barra de menus")}</span>
        <label class="check">
          <input type="checkbox" bind:checked={ui.menuBar} data-testid="menu-bar" />
          {t("Mostrar a barra de menus (Arquivo, Exibir…)")}
        </label>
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
        <span class="label">{t("Lateral")}</span>
        <div class="inline">
          <span class="muted">{t("{n} px (arraste a borda para mudar)", { n: ui.side })}</span>
          {#if ui.side !== 230}<button class="btn ghost" onclick={() => ui.setSide(230)}>{t("Restaurar")}</button>{/if}
        </div>
      </div>
    </section>
  {:else if section === "account"}
    <section id="settings-account" data-testid="settings-account">
      <h3>{t("Conta e sincronização")}</h3>
      <AccountCard />
    </section>
  {:else if section === "network" && store.workspace && net}
    <section data-testid="settings-network">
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
      <h4>{t("Certificados de cliente (mTLS)")}</h4>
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
  {:else if section === "cookies" && store.workspace}
    <section data-testid="settings-cookies">
      <div class="sec-head">
        <h3>Cookies</h3>
        <span class="spacer"></span>
        {#if cookies.length}<button class="btn ghost" onclick={() => delCookie(null)} data-testid="cookies-clear"><Icon name="trash" size={14} />{t("Apagar todos")}</button>{/if}
      </div>
      <p class="hint">{t("{n} guardado(s), só na memória: somem ao fechar o workspace", { n: cookies.length })}</p>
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
  {:else if section === "import" && store.workspace}
    <section data-testid="settings-import">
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
            {#if report.kind === "dump"}
              <strong>{report.name}</strong>: {t("{c} collections e {e} ambientes, {requests} requisições em {folders} pastas.", { c: report.collections, e: report.environments, requests: report.requests, folders: report.folders })}
            {:else if report.kind !== "environment"}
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
  {:else if section === "ai"}
    <section id="settings-ai" data-testid="settings-ai">
      <h3>{t("Inteligência artificial")}</h3>
      <AiSettings />
    </section>
  {:else if section === "mcp"}
    <section data-testid="settings-mcp">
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
          <h4>{t("Para o Claude Code, rode no terminal:")}</h4>
          <div class="cmd">
            <code class="mono">claude mcp add --transport http raven {mcp.url} --header "Authorization: Bearer …"</code>
            <button class="btn" onclick={() => copy(claudeCmd, "cmd")} data-testid="mcp-copy-command">{copied === "cmd" ? t("Copiado") : t("Copiar comando")}</button>
          </div>
        {/if}
      {/if}
    </section>
  {:else if section === "recording"}
    <section data-testid="settings-recording">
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
  {:else if section === "shortcuts"}
    <section data-testid="settings-shortcuts">
      <h3>{t("Atalhos")}</h3>
      <ShortcutsSettings />
    </section>
  {:else if section === "workspace" && store.workspace}
    <section data-testid="settings-workspace">
      <h3>Workspace</h3>
      <div class="prefs">
        <span class="label">{t("Nome")}</span>
        <span>{store.workspace.name}</span>
        <span class="label">{t("Pasta")}</span>
        <span class="mono path" data-sensitive data-testid="workspace-root">{store.workspace.root}</span>
      </div>
      <div class="actions"><button class="btn" onclick={() => api.closeWorkspace()} data-testid="workspace-switch">{t("Trocar de workspace")}</button></div>
    </section>
  {:else if section === "about"}
    <section class="about" data-testid="settings-about">
      <img src="/favicon.svg" alt="" class="logo" />
      <div>
        <h3>Raven{#if version}<span class="ver mono">{version}</span>{/if}</h3>
        <p class="hint">{t("Cliente de API. Sem conta, sem nuvem, sem propaganda. Suas collections são arquivos.")}</p>
        <div class="actions">
          <button class="btn" onclick={() => updater.check(true)} disabled={updater.checking} data-testid="about-check-update">{t("Procurar atualizações")}</button>
        </div>
      </div>
    </section>
  {:else}
    <section>
      <p class="hint">{t("Abra um workspace para ver esta seção.")}</p>
    </section>
  {/if}
</div>

<style>
  .settings {
    min-width: 0;
  }

  /* Seções simples: título 16/600, subtítulos 13/600, sem cartões. */
  h3 {
    margin: 0 0 6px;
    font-size: 16px;
    font-weight: 600;
  }

  h4 {
    margin: 14px 0 4px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }

  .hint {
    margin: 0 0 10px;
    line-height: 1.5;
  }

  .prefs {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 10px 16px;
    margin-top: 10px;
  }

  .prefs .label {
    color: var(--text);
  }

  .prefs .segmented {
    justify-self: start;
  }

  .prefs .field {
    max-width: 460px;
  }

  .lang {
    justify-self: start;
    width: 220px;
  }

  .num {
    width: 120px;
  }

  .zoom-range {
    width: 160px;
    accent-color: var(--accent);
  }

  .zoom {
    min-width: 4.5ch;
    text-align: right;
    color: var(--muted);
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

  .sec-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .sec-head h3 {
    margin: 0;
  }

  .small {
    font-size: 12px;
  }

  .cookies td {
    font-size: 12.5px;
  }

  .cookies .val {
    max-width: 220px;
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

  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }

  .inline {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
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
    background: var(--field);
    padding: 6px 8px;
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
    color: var(--accent-fg);
    padding: 0;
    font-size: 13px;
  }

  code {
    font-family: var(--mono);
    font-size: 12.5px;
  }

  .path {
    font-size: 12.5px;
    word-break: break-all;
  }

  .about {
    display: flex;
    align-items: center;
    gap: 16px;
  }

  .logo {
    width: 56px;
    height: 56px;
  }

  .ver {
    margin-left: 8px;
    font-size: 12.5px;
    font-weight: 400;
    color: var(--muted);
  }
  .swatch {
    width: 18px;
    height: 18px;
    border-radius: 4px;
    border: 1px solid var(--border-strong);
    flex: none;
  }
  .home-path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 360px;
  }
</style>
