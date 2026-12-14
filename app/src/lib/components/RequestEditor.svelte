<script lang="ts">
  import ExampleEditor from "./ExampleEditor.svelte";
  import MarkdownEditor from "./MarkdownEditor.svelte";
  import { onMount } from "svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import Icon from "./Icon.svelte";
  import KeyValueEditor from "./KeyValueEditor.svelte";
  import AutoHeaders from "./AutoHeaders.svelte";
  import ResponseView from "./ResponseView.svelte";
  import SplitPane from "./SplitPane.svelte";
  import VarInput from "./VarInput.svelte";
  import GraphqlBody from "./GraphqlBody.svelte";
  import StreamView from "./StreamView.svelte";
  import { store, isDirty, fillTab, toRequest, type Tab } from "$lib/store.svelte";
  import { ui } from "$lib/ui.svelte";
  import { api, pickAnyFile } from "$lib/api";
  import { methodColor, parentOf, prettyJson } from "$lib/format";
  import { METHODS, mimeFor, streamKind, type Auth, type BodyMode, type Row } from "$lib/types";
  import { parseQuery, pathParams, withQuery } from "$lib/query";
  import AuthEditor from "./AuthEditor.svelte";
  import { tick, untrack } from "svelte";
  import { t, tn } from "$lib/i18n.svelte";

  let { tab }: { tab: Tab } = $props();

  let urlInput = $state<HTMLInputElement | null>(null);
  onMount(() => {
    // Aba nova e vazia: já dá para digitar a URL.
    if (!tab.path && !tab.url) urlInput?.focus();
  });

  // Cronômetro enquanto envia.
  let now = $state(Date.now());
  $effect(() => {
    if (!tab.sending) return;
    const timer = setInterval(() => (now = Date.now()), 100);
    return () => clearInterval(timer);
  });
  const elapsed = $derived(tab.sending && tab.sentAt ? Math.max(0, now - tab.sentAt) : 0);

  /** Pastas do caminho, para o "breadcrumb". */
  const crumbs = $derived(tab.path ? tab.path.split("/").slice(0, -1) : []);

  async function copyCurl() {
    const code = await store.attempt(() => api.generateCode(tab.path, toRequest(tab), "curl"));
    if (code) {
      await navigator.clipboard.writeText(code);
      store.toast("ok", t("curl copiado"));
    }
  }

  /** Colar um `curl ...` na URL preenche a requisição inteira. */
  async function pasteUrl(e: ClipboardEvent) {
    const text = e.clipboardData?.getData("text/plain")?.trim() ?? "";
    if (!/^curl(\.exe)?\s/i.test(text)) return;
    e.preventDefault();
    try {
      const req = await api.parseCurl(text);
      fillTab(tab, req);
      store.toast("ok", t("Requisição montada a partir do curl"), {
        label: t("Ver headers"),
        run: () => (section = "headers"),
      });
    } catch (err) {
      store.toast("error", `curl: ${err}`);
    }
  }

  function moreMenu(e: MouseEvent) {
    const p = tab.path;
    store.openMenu(e, [
      { label: t("Duplicar"), icon: "duplicate", disabled: !p, run: () => p && store.duplicateItem(p) },
      { label: t("Renomear"), icon: "pencil", disabled: !p, run: () => p && store.renameItem(p, tab.name) },
      { label: t("Rodar testes"), icon: "play", disabled: !p, run: () => p && store.runTarget(p) },
      { label: t("Gerar código…"), icon: "code", shortcut: "Ctrl+Shift+C", run: () => (store.codeFor = tab.id) },
      { label: t("Comparar respostas…"), icon: "switch", run: () => (store.compareFor = tab.id) },
      { label: t("Copiar como curl"), icon: "copy", run: copyCurl },
      { label: t("Copiar caminho"), icon: "copy", disabled: !p, run: () => p && navigator.clipboard.writeText(p) },
      {
        label: ui.layout === "columns" ? t("Resposta embaixo") : t("Resposta ao lado"),
        icon: ui.layout === "columns" ? "split-v" : "split-h",
        separator: true,
        run: () => (ui.layout = ui.layout === "columns" ? "rows" : "columns"),
      },
      { label: t("Apagar"), icon: "trash", danger: true, separator: true, disabled: !p, run: () => p && store.deleteItem(p, tab.name) },
    ]);
  }

  /** Exemplo aberto para edição na aba Exemplos. */
  let openEx = $state<number | null>(null);
  type Section = "params" | "auth" | "headers" | "body" | "scripts" | "examples" | "options" | "docs";
  let section = $state<Section>("params");

  // Params: linhas da query string, sincronizadas com a URL nos dois sentidos.
  let paramRows = $state<Row[]>([]);
  $effect(() => {
    const fromUrl = parseQuery(tab.url);
    const mine = untrack(() => paramRows).filter((r) => r.key !== "" || r.value !== "");
    if (JSON.stringify(fromUrl) !== JSON.stringify(mine.map((r) => ({ key: r.key, value: r.value })))) paramRows = fromUrl;
  });
  function paramsChanged() {
    tab.url = withQuery(tab.url, paramRows);
  }
  const pathNames = $derived(pathParams(tab.url));
  // Cada :nome da URL ganha um campo (vazio não conta como alteração).
  $effect(() => {
    for (const n of pathNames) if (untrack(() => tab.pathParams[n]) === undefined) tab.pathParams[n] = "";
  });
  const paramCount = $derived(parseQuery(tab.url).length + pathNames.length);
  const optionCount = $derived(
    [tab.options.timeout_ms, tab.options.follow_redirects, tab.options.verify_tls].filter((v) => v != null && v !== 0).length,
  );

  /** Tri-estado dos ajustes: null = padrão do workspace. */
  function tri(v: boolean | null | undefined): string {
    return v == null ? "" : v ? "sim" : "nao";
  }
  function fromTri(s: string): boolean | null {
    return s === "" ? null : s === "sim";
  }

  // Auth herdada (para mostrar de onde vem).
  let inheritedAuth = $state<{ auth: Auth; from: string } | null>(null);
  $effect(() => {
    const p = tab.path;
    void store.treeVersion;
    if (!p) {
      inheritedAuth = null;
      return;
    }
    api.inheritedAuth(p).then((a) => (inheritedAuth = a)).catch(() => (inheritedAuth = null));
  });
  const authLabel = $derived(
    tab.auth ? ({ none: t("nenhuma"), bearer: "bearer", basic: "basic", api_key: "api key", oauth2: "oauth2", awsv4: "aws", digest: "digest", oauth1: "oauth1", inherit: "" })[tab.auth.type] : inheritedAuth ? t("herdada") : "",
  );
  let scriptPhase = $state<"pre" | "post">("post");

  const headerCount = $derived(tab.headers.filter((h) => h.key.trim()).length);
  const scriptCount = $derived((tab.pre.trim() ? 1 : 0) + (tab.post.trim() ? 1 : 0));

  // Abas da requisição. As que não cabem na largura vão para "Mais"; a ativa sempre aparece.
  type TabDef = { id: Section; label: string; badge: string | number };
  const tabDefs = $derived<TabDef[]>(
    [
      { id: "params", label: "Params", badge: paramCount || "" },
      { id: "auth", label: "Auth", badge: authLabel || "" },
      { id: "headers", label: "Headers", badge: headerCount || "" },
      { id: "body", label: t("Corpo"), badge: tab.bodyMode === "binary" ? t("arquivo") : tab.bodyMode !== "none" ? tab.bodyMode : "" },
      { id: "scripts", label: "Scripts", badge: scriptCount || "" },
      { id: "examples", label: t("Exemplos"), badge: tab.examples.length || "" },
      { id: "options", label: t("Ajustes"), badge: optionCount || "" },
      { id: "docs", label: "Docs", badge: tab.docs.trim() ? "•" : "" },
    ].filter((d) => !kind || !["body", "scripts", "examples"].includes(d.id)) as TabDef[],
  );
  let tabsEl = $state<HTMLElement | null>(null);
  let measureEl = $state<HTMLElement | null>(null);
  let tabsWidth = $state(0);
  let fit = $state(99);

  $effect(() => {
    void tabDefs;
    const w = tabsWidth;
    if (!measureEl || !w) return;
    const widths = [...measureEl.children].map((e) => (e as HTMLElement).offsetWidth + 2);
    const more = widths.pop() ?? 70;
    const total = widths.reduce((a, b) => a + b, 0);
    if (total <= w) {
      fit = widths.length;
      return;
    }
    let sum = 0;
    let n = 0;
    while (n < widths.length && sum + widths[n] <= w - more) sum += widths[n++];
    fit = Math.max(1, n);
  });

  const shownTabs = $derived.by(() => {
    const vis = tabDefs.slice(0, fit);
    const active = tabDefs.find((d) => d.id === section);
    if (active && !vis.includes(active)) vis[vis.length - 1] = active;
    return vis;
  });
  const hiddenTabs = $derived(tabDefs.filter((d) => !shownTabs.includes(d)));

  function hiddenTabsMenu(e: MouseEvent) {
    store.openMenu(
      e,
      hiddenTabs.map((d) => ({ label: d.badge ? `${d.label} (${d.badge})` : d.label, run: () => (section = d.id) })),
    );
  }
  const dirty = $derived(isDirty(tab));

  const BODY_MODES: [BodyMode, string][] = [
    ["none", "Nenhum"],
    ["json", "JSON"],
    ["text", "Texto"],
    ["form", "Form"],
    ["multipart", "Multipart"],
    ["graphql", "GraphQL"],
    ["binary", "Arquivo (binário)"],
  ];

  let sectionEl = $state<HTMLElement | null>(null);
  // WebSocket/SSE: sem corpo, scripts e exemplos; o painel da direita vira a linha do tempo.
  const kind = $derived(streamKind(tab.method, tab.url));
  const streamOpen = $derived(!!store.streamOf(tab)?.info?.open);
  $effect(() => {
    if (kind && (section === "body" || section === "scripts" || section === "examples")) section = "params";
  });
  // Paleta: "Ir para: Corpo" etc.
  $effect(() => {
    const on = async (e: Event) => {
      section = (e as CustomEvent<Section>).detail;
      // Foco na aba da seção (Tab entra nela). Não no primeiro botão: pode ser "apagar".
      await tick();
      sectionEl?.querySelector<HTMLElement>('[role=tab][aria-selected="true"]')?.focus();
    };
    window.addEventListener("raven:section", on);
    return () => window.removeEventListener("raven:section", on);
  });

  function setBodyMode(m: BodyMode) {
    tab.bodyMode = m;
    // GraphQL é sempre POST (a não ser que já tenham escolhido outro).
    if (m === "graphql" && tab.method === "GET") tab.method = "POST";
  }

  $effect(() => {
    // Sempre uma linha vazia no fim do multipart.
    const last = tab.multipart[tab.multipart.length - 1];
    if (!last || last.key !== "" || last.value !== "") tab.multipart.push({ key: "", value: "", file: false });
  });

  async function save() {
    if (tab.path) return store.saveTab(tab);
    const folder = await store.ask(t("Salvar em qual pasta? (vazio = raiz)"), "", t("Salvar"));
    if (folder === null) return;
    await store.saveTab(tab, folder === "/" ? "" : folder);
  }

  async function saveExample() {
    const r = tab.outcome?.response;
    if (!r || !tab.path) return;
    const name = await store.ask(t("Nome do exemplo"), r.status >= 400 ? t("erro {status}", { status: r.status }) : t("sucesso"), t("Salvar"));
    if (!name) return;
    const headers: Record<string, string> = {};
    for (const h of r.headers) {
      if (h.name.toLowerCase() === "content-type") headers["Content-Type"] = h.value;
    }
    const req = await store.attempt(
      () => api.saveExample(tab.path!, { name, status: r.status, headers, body: r.body }),
      t('Exemplo "{name}" salvo. O mock já responde com ele.', { name }),
    );
    if (req) {
      tab.examples = req.examples ?? [];
      tab.saved = JSON.stringify({ ...JSON.parse(tab.saved || "{}"), examples: tab.examples });
    }
  }

  function addTest(code: string) {
    tab.post = tab.post.trim() ? `${tab.post.replace(/\s+$/, "")}\n${code}\n` : `${code}\n`;
    store.toast("ok", t("Teste criado no pós-script. Envie de novo para rodar."), {
      label: t("Ver"),
      run: () => {
        section = "scripts";
        scriptPhase = "post";
      },
    });
  }

  async function pickBinaryFile() {
    const f = await pickAnyFile(t("Escolher arquivo"));
    if (f) tab.binaryFile = f;
  }

  async function pickPartFile(i: number) {
    const f = await pickAnyFile(t("Escolher arquivo"));
    if (f) {
      tab.multipart[i].value = f;
      tab.multipart[i].file = true;
    }
  }
</script>

<div class="editor" data-testid="request-editor">
  <div class="title-row">
    <div class="crumbs" data-sensitive data-testid="request-path" title={tab.path ?? t("avulsa, não salva")}>
      {#if tab.path}
        {#each crumbs as c (c)}<span class="crumb">{c}</span><span class="sep">/</span>{/each}
      {:else}
        <span class="crumb scratch">{t("avulsa")}</span><span class="sep">/</span>
      {/if}
    </div>
    <input class="name" bind:value={tab.name} spellcheck="false" aria-label={t("Nome da requisição")} data-testid="request-name" />
    {#if dirty}<span class="unsaved" title={t("Alterações não salvas")}>{t("não salvo")}</span>{/if}
    <span class="spacer"></span>
    {#if tab.path && !kind}
      <button class="btn ghost" onclick={() => store.runTarget(tab.path!)} title={t("Roda os scripts e testes desta requisição")} data-testid="request-run"><Icon name="play" size={15} />{t("Testar")}</button>
    {/if}
    <button class="btn" class:accent={dirty} onclick={save} disabled={!!tab.path && !dirty} title="Ctrl+S" data-testid="save-button">
      <Icon name="save" size={15} />{tab.path ? t("Salvar") : t("Salvar…")}
    </button>
    <button class="icon" onclick={moreMenu} title={t("Mais ações")} aria-label={t("Mais ações")} data-testid="request-more"><Icon name="more" size={18} /></button>
  </div>

  <form
    class="line"
    onsubmit={(e) => {
      e.preventDefault();
      if (tab.sending && !kind) store.cancel(tab);
      else store.send(tab);
    }}
  >
    <div class="reqbar">
      <select class="method" style:--m={methodColor(tab.method)} bind:value={tab.method} aria-label={t("Método")} data-testid="method-select">
        {#each METHODS as m (m)}<option value={m}>{m}</option>{/each}
      </select>
      <div class="url">
        <VarInput bind:value={tab.url} bind:input={urlInput} placeholder={t("{{base_url}}/recurso  ·  digite {{ para variáveis")} ariaLabel="URL" testid="url-input" onpaste={pasteUrl} />
      </div>
    </div>
    {#if kind}
      {#if streamOpen}
        <button class="btn danger send" type="submit" data-testid="disconnect-button">
          <Icon name="stop" size={15} />{t("Desconectar")}
        </button>
      {:else}
        <button class="btn primary send" type="submit" disabled={!tab.url.trim()} title="Ctrl+Enter" data-testid="connect-button">
          <Icon name="plug" size={15} />{t("Conectar")}
        </button>
      {/if}
    {:else if tab.sending}
      <button class="btn danger send" type="submit" data-testid="cancel-button">
        <Icon name="stop" size={15} />{t("Cancelar")} <span class="timer">{(elapsed / 1000).toFixed(1)}s</span>
      </button>
    {:else}
      <button class="btn primary send" type="submit" disabled={!tab.url.trim()} title="Ctrl+Enter" data-testid="send-button">
        <Icon name="send" size={15} />{t("Enviar")}
      </button>
    {/if}
  </form>

  <SplitPane vertical={ui.layout === "rows"} bind:ratio={ui.split}>
    {#snippet first()}
    <section class="request" bind:this={sectionEl}>
      <div class="tabs fit" role="tablist" bind:this={tabsEl} bind:clientWidth={tabsWidth}>
        {#each shownTabs as tb (tb.id)}
          <button role="tab" aria-selected={section === tb.id} onclick={() => (section = tb.id)} data-testid="tab-{tb.id}">
            {tb.label}{#if tb.badge}<span class="count">{tb.badge}</span>{/if}
          </button>
        {/each}
        {#if hiddenTabs.length}
          <button class="more-tabs" aria-haspopup="menu" onclick={hiddenTabsMenu} data-testid="tab-more">
            {t("Mais")}{#if hiddenTabs.some((d) => d.badge)}<span class="count">•</span>{/if}<Icon name="caret-down" size={11} />
          </button>
        {/if}
      </div>
      <!-- Cópia invisível só para medir a largura de cada aba. -->
      <div class="tabs measure" aria-hidden="true" bind:this={measureEl}>
        {#each tabDefs as tb (tb.id)}
          <button tabindex="-1">{tb.label}{#if tb.badge}<span class="count">{tb.badge}</span>{/if}</button>
        {/each}
        <button tabindex="-1">{t("Mais")}<span class="count">•</span><Icon name="caret-down" size={11} /></button>
      </div>

      {#if section === "params"}
        {#if pathNames.length}
          <h4 class="sub">{t("Caminho")}</h4>
          <div class="path-params" data-sensitive data-testid="path-params">
            {#each pathNames as n (n)}
              <span class="mono pname">:{n}</span>
              <VarInput bind:value={tab.pathParams[n]} placeholder={t("valor (aceita {{variável}})")} ariaLabel={t("Valor de :{n}", { n })} testid="path-param-{n}" />
            {/each}
          </div>
          <h4 class="sub">Query</h4>
        {/if}
        <div data-sensitive><KeyValueEditor bind:rows={paramRows} testid="param" onchange={paramsChanged} /></div>
        <p class="hint">{t("Editar aqui muda a URL, e o contrário também. Use")} <code>/users/:id</code> {t("na URL para um campo de caminho.")}</p>
      {:else if section === "auth"}
        <div data-sensitive><AuthEditor bind:auth={tab.auth} inherited={inheritedAuth} /></div>
      {:else if section === "options"}
        <div class="options">
          <label for="opt-timeout">Timeout</label>
          <div class="inline">
            <input
              id="opt-timeout"
              class="field mono"
              type="number"
              min="0"
              step="1000"
              placeholder={t("padrão")}
              value={tab.options.timeout_ms ?? ""}
              oninput={(e) => (tab.options.timeout_ms = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}
              data-testid="opt-timeout"
            />
            <span class="muted">{t("ms (vazio = o do workspace, 60 s)")}</span>
          </div>
          <label for="opt-redirects">{t("Seguir redirecionamentos")}</label>
          <select id="opt-redirects" class="field" value={tri(tab.options.follow_redirects)} onchange={(e) => (tab.options.follow_redirects = fromTri(e.currentTarget.value))} data-testid="opt-redirects">
            <option value="">{t("Padrão (sim, até 10)")}</option>
            <option value="sim">{t("Sim")}</option>
            <option value="nao">{t("Não: mostra o 3xx")}</option>
          </select>
          <label for="opt-tls">{t("Verificar certificado TLS")}</label>
          <select id="opt-tls" class="field" value={tri(tab.options.verify_tls)} onchange={(e) => (tab.options.verify_tls = fromTri(e.currentTarget.value))} data-testid="opt-tls">
            <option value="">{t("Padrão do workspace")}</option>
            <option value="sim">{t("Sim")}</option>
            <option value="nao">{t("Não: aceita autoassinado (só desenvolvimento)")}</option>
          </select>
          <span></span>
          <p class="hint">{t("Proxy, CA própria e cookies ficam em Ajustes > Rede (valem para o workspace).")}</p>
        </div>
      {:else if section === "headers"}
        <div data-sensitive><KeyValueEditor bind:rows={tab.headers} testid="header" /></div>
        <AutoHeaders bind:tab />
        {#if tab.path && parentOf(tab.path)}
          <p class="hint">{t("Headers da pasta entram quando a requisição não define o mesmo nome.")}</p>
        {/if}
      {:else if section === "body"}
        <div class="pane">
          <div class="bar">
            <div class="segmented" role="radiogroup" aria-label={t("Tipo do corpo")}>
              {#each BODY_MODES as [value, label] (value)}
                <button type="button" role="radio" aria-checked={tab.bodyMode === value} onclick={() => setBodyMode(value)} data-testid="body-mode-{value}">{t(label)}</button>
              {/each}
            </div>
            {#if tab.bodyMode === "json"}
              <button class="btn" onclick={() => (tab.bodyText = prettyJson(tab.bodyText))} data-testid="body-format">{t("Formatar")}</button>
            {/if}
          </div>
          {#if tab.bodyMode === "none"}
            <p class="empty">{t("Esta requisição não envia corpo.")}</p>
          {:else if tab.bodyMode === "json" || tab.bodyMode === "text"}
            {#key tab.id + tab.bodyMode}
              <CodeEditor bind:value={tab.bodyText} language={tab.bodyMode === "json" ? "json" : "text"} placeholder={tab.bodyMode === "json" ? '{ "name": "Ana" }' : ""} testid="body-input" />
            {/key}
          {:else if tab.bodyMode === "form"}
            <KeyValueEditor bind:rows={tab.form} testid="form" />
          {:else if tab.bodyMode === "graphql"}
            <GraphqlBody {tab} />
          {:else if tab.bodyMode === "binary"}
            <div class="parts" data-testid="binary-body">
              <div class="binary">
                <input class="field mono" placeholder={t("Caminho do arquivo")} bind:value={tab.binaryFile} data-testid="binary-path" />
                <button class="btn" onclick={pickBinaryFile} data-testid="binary-pick">{t("Escolher arquivo")}</button>
              </div>
              <p class="hint">{t("Vai como bytes crus. Content-Type pela extensão ({type}), a não ser que a requisição tenha um.", { type: mimeFor(tab.binaryFile) })} {t("Caminho relativo vale a partir da pasta do workspace.")}</p>
            </div>
          {:else}
            <div class="parts" data-testid="multipart">
              {#each tab.multipart as part, i (i)}
                <div class="part">
                  <input class="field mono" placeholder={t("Nome")} bind:value={part.key} data-testid="multipart-key-{i}" />
                  <input class="field mono" placeholder={part.file ? t("Caminho do arquivo") : t("Valor")} bind:value={part.value} data-testid="multipart-value-{i}" />
                  <label class="check"><input type="checkbox" bind:checked={part.file} data-testid="multipart-file-{i}" /> {t("arquivo")}</label>
                  <button class="icon" title={t("Escolher arquivo")} onclick={() => pickPartFile(i)} data-testid="multipart-pick-{i}">…</button>
                  <button class="icon" title={t("Remover")} disabled={i === tab.multipart.length - 1} onclick={() => tab.multipart.splice(i, 1)} data-testid="multipart-remove-{i}">×</button>
                </div>
              {/each}
              <p class="hint">{t("Caminho relativo vale a partir da pasta do workspace.")}</p>
            </div>
          {/if}
        </div>
      {:else if section === "docs"}
        <div class="pane">
          {#key tab.id}
            <MarkdownEditor bind:value={tab.docs} testid="req-docs" />
          {/key}
        </div>
      {:else if section === "scripts"}
        <div class="pane">
          <div class="bar">
            <div class="segmented" role="radiogroup" aria-label={t("Momento do script")}>
              <button type="button" role="radio" aria-checked={scriptPhase === "pre"} onclick={() => (scriptPhase = "pre")} data-testid="script-pre">
                {t("Antes")}{#if tab.pre.trim()} •{/if}
              </button>
              <button type="button" role="radio" aria-checked={scriptPhase === "post"} onclick={() => (scriptPhase = "post")} data-testid="script-post">
                {t("Depois")}{#if tab.post.trim()} •{/if}
              </button>
            </div>
            <span class="hint inline">
              {scriptPhase === "pre" ? "req, env, vars, console" : t("res, expect, test, env, vars, console · pm.* funciona")}
            </span>
          </div>
          {#key tab.id + scriptPhase}
            {#if scriptPhase === "pre"}
              <CodeEditor bind:value={tab.pre} language="javascript" placeholder={'req.setHeader("X-Request-Id", String(Date.now()));'} testid="script-pre-input" />
            {:else}
              <CodeEditor bind:value={tab.post} language="javascript" placeholder={'expect(res.status).toBe(200);\nenv.set("token", res.json().token);'} testid="script-post-input" />
            {/if}
          {/key}
        </div>
      {:else}
        <div class="pane">
          {#if tab.examples.length}
            <ul class="examples" data-testid="examples">
              {#each tab.examples as ex, i (i)}
                <li class:open={openEx === i}>
                  <button class="ex-head" onclick={() => (openEx = openEx === i ? null : i)} aria-expanded={openEx === i} data-testid="example-open-{i}">
                    <span class="chev"><Icon name={openEx === i ? "caret-down" : "caret-right"} size={12} /></span>
                    <span class="ex-status" style:color={ex.status >= 400 ? "var(--danger)" : ex.status >= 300 ? "var(--warn)" : "var(--ok)"}>{ex.status}</span>
                    <span class="ex-name">{ex.name}</span>
                    {#if ex.when && Object.keys(ex.when).length}<span class="badge" title={t("Só responde quando a requisição bate")}>{t("regras")}</span>{/if}
                    {#if ex.delay_ms}<span class="badge">{ex.delay_ms} ms</span>{/if}
                    <span class="ex-size">{tn(ex.body.length, "{n} caractere", "{n} caracteres")}</span>
                  </button>
                  <button class="icon" title={t("Remover exemplo")} onclick={() => { tab.examples.splice(i, 1); openEx = null; }} data-testid="example-remove-{i}">×</button>
                  {#if openEx === i}
                    <div class="ex-body">
                      {#key tab.id + i}<ExampleEditor {ex} {pathNames} />{/key}
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
            <p class="hint">{t("O mock responde com o exemplo cujas regras batem, senão com o primeiro sem regras. Corpo aceita")} <code>{"{{request.params.id}}"}</code> {t("e afins. Ctrl+S salva.")}</p>
          {:else}
            <p class="empty">{t("Sem exemplos. Envie a requisição e use “Salvar como exemplo” na resposta.")}</p>
          {/if}
        </div>
      {/if}
    </section>

    {/snippet}
    {#snippet second()}
      {#if kind}
        <StreamView {tab} {kind} />
      {:else}
      <ResponseView outcome={tab.outcome} sending={tab.sending} {elapsed} canSaveExample={!!tab.path} onSaveExample={saveExample} onCancel={() => store.cancel(tab)} onAddTest={addTest} />
      {/if}
    {/snippet}
  </SplitPane>
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 12px 0 14px;
    min-width: 0;
  }

  .crumbs {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    flex-shrink: 1;
    overflow: hidden;
    font-size: 12.5px;
    color: var(--faint);
    white-space: nowrap;
  }

  .crumb {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .crumb.scratch {
    color: var(--warn);
  }

  .sep {
    color: var(--border-strong);
  }

  .name {
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: none;
    font-weight: 600;
    font-size: 14.5px;
    padding: 3px 6px;
    min-width: 8ch;
    width: 28ch;
    flex-shrink: 1;
  }

  .name:hover {
    border-color: var(--border);
  }

  .name:focus {
    outline: none;
    border-color: var(--accent);
    background: var(--surface-2);
  }

  .unsaved {
    font-size: 11px;
    color: var(--accent-fg);
    background: var(--accent-soft);
    padding: 1px 7px;
    border-radius: 8px;
    white-space: nowrap;
  }

  .btn.accent {
    border-color: var(--accent);
    color: var(--accent-fg);
  }

  .spacer {
    flex: 1;
  }

  .line {
    display: flex;
    gap: 8px;
    padding: 10px 12px 12px;
  }

  .reqbar {
    flex: 1;
    min-width: 0;
    display: flex;
    height: 36px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    background: var(--surface-2);
    overflow: hidden;
  }

  .reqbar:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .method {
    flex: none;
    width: 100px;
    padding: 0 8px 0 12px;
    border: 0;
    border-right: 1px solid var(--border);
    background: color-mix(in srgb, var(--m) 10%, transparent);
    color: var(--m);
    font-family: var(--mono);
    font-weight: 600;
    font-size: 12.5px;
    outline: none;
  }

  .method option {
    color: var(--text);
    background: var(--surface-2);
  }

  .url {
    flex: 1;
    min-width: 0;
    display: flex;
  }

  .url :global(.var-input) {
    flex: 1;
    height: 100%;
    border: 0;
    border-radius: 0;
    background: none;
    font-size: 13px;
  }

  .url :global(.var-input:focus-within) {
    box-shadow: none;
  }

  .send {
    height: 36px;
    min-width: 112px;
    border-radius: var(--radius-large);
  }

  .timer {
    font-family: var(--mono);
    font-size: 11.5px;
    opacity: 0.85;
  }

  .sub {
    margin: 12px 14px 4px;
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .path-params {
    display: grid;
    grid-template-columns: minmax(80px, max-content) minmax(0, 1fr);
    align-items: center;
    gap: 6px 10px;
    padding: 4px 14px 8px;
  }

  .pname {
    font-size: 12.5px;
    color: var(--accent);
  }

  .options {
    display: grid;
    grid-template-columns: 180px minmax(0, 360px);
    align-items: center;
    gap: 10px 14px;
    padding: 14px;
    font-size: 13px;
  }

  .options label {
    color: var(--muted);
  }

  .options .inline {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .options input[type="number"] {
    width: 120px;
  }

  .options .hint {
    margin: 0;
    padding: 0;
  }

  .request {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .pane {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    padding: 12px;
    gap: 10px;
  }

  .bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .hint {
    color: var(--muted);
    font-size: 12.5px;
    margin: 0 12px 12px;
  }

  .hint.inline {
    margin: 0;
  }

  .pane .hint {
    margin: 0;
  }

  .parts {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .binary {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 6px;
    align-items: center;
  }

  .part {
    display: grid;
    grid-template-columns: minmax(100px, 1fr) 2fr auto 28px 28px;
    gap: 6px;
    align-items: center;
  }

  .check {
    font-size: 12.5px;
    color: var(--muted);
    display: flex;
    gap: 4px;
    align-items: center;
  }

  .examples {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .examples li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 28px;
    align-items: center;
    gap: 4px;
    padding: 2px 6px 2px 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .examples li.open {
    border-color: var(--border-strong);
  }

  .ex-head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 6px;
    background: none;
    border: 0;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .ex-head .ex-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chev {
    color: var(--muted);
    display: inline-flex;
  }

  .badge {
    font-size: 10.5px;
    padding: 1px 6px;
    border-radius: 99px;
    color: var(--accent);
    background: var(--accent-soft);
  }

  .ex-body {
    grid-column: 1 / -1;
    border-top: 1px solid var(--border);
  }

  .ex-status {
    font-family: var(--mono);
    font-weight: 600;
  }

  .ex-size {
    color: var(--muted);
    font-size: 12px;
  }

  code {
    font-family: var(--mono);
    font-size: 12px;
  }
</style>
