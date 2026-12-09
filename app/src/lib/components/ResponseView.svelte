<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import JsonTree from "./JsonTree.svelte";
  import type { SendOutcome } from "$lib/types";
  import { store } from "$lib/store.svelte";
  import { api, saveDialog } from "$lib/api";
  import { queryJson } from "$lib/jpath";
  import { formatSize, formatTime, prettyJson, statusClass } from "$lib/format";
  import { tError, t, tn } from "$lib/i18n.svelte";

  let {
    outcome,
    sending,
    elapsed = 0,
    canSaveExample,
    onSaveExample,
    onCancel,
    onAddTest,
  }: {
    outcome: SendOutcome | null;
    sending: boolean;
    elapsed?: number;
    canSaveExample: boolean;
    onSaveExample: () => void;
    onCancel?: () => void;
    onAddTest?: (code: string) => void;
  } = $props();

  type Tab = "body" | "headers" | "tests" | "console" | "sent";
  type Mode = "pretty" | "tree" | "raw" | "preview";
  let tab = $state<Tab>("body");
  let mode = $state<Mode>("pretty");
  let filter = $state("");
  let copied = $state(false);
  let editor = $state<{ openSearch: () => void } | null>(null);

  const response = $derived(outcome?.response ?? null);
  const contentType = $derived(response?.headers.find((h) => h.name.toLowerCase() === "content-type")?.value ?? "");
  const parsed = $derived.by(() => {
    if (!response?.body || response.body_base64) return undefined;
    try {
      return JSON.parse(response.body) as unknown;
    } catch {
      return undefined;
    }
  });
  const isJson = $derived(parsed !== undefined);
  const isHtml = $derived(contentType.includes("html"));
  const isImage = $derived(contentType.startsWith("image/") && !!response?.body_base64 || contentType.includes("svg"));
  const isPdf = $derived(contentType.includes("pdf"));
  const canPreview = $derived(isHtml || isImage || isPdf);
  const binary = $derived(!!response?.body_base64);

  const filtered = $derived.by((): { text: string; error?: string; count?: number } => {
    if (!isJson || !filter.trim()) return { text: isJson ? JSON.stringify(parsed, null, 2) : (response?.body ?? "") };
    try {
      const r = queryJson(parsed, filter);
      const v = r.multi ? r.values : r.values[0];
      return { text: v === undefined ? "" : JSON.stringify(v, null, 2), count: r.values.length };
    } catch (e) {
      return { text: "", error: String((e as Error).message ?? e) };
    }
  });
  /** A árvore mostra o que o filtro achou (ou o JSON inteiro). */
  const treeView = $derived.by((): { value: unknown; prefix: string | null } => {
    if (!filter.trim() || filtered.error) return { value: parsed, prefix: "$" };
    try {
      const r = queryJson(parsed, filter);
      if (r.multi) return { value: r.values, prefix: null };
      const f = filter.trim();
      return { value: r.values[0], prefix: f.startsWith("$") ? f : "$" + (f.startsWith(".") || f.startsWith("[") ? "" : ".") + f };
    } catch {
      return { value: parsed, prefix: "$" };
    }
  });
  const shownBody = $derived(mode === "raw" ? (response?.body ?? "") : isJson ? filtered.text : response?.body ? prettyJson(response.body) : "");
  const passed = $derived(outcome?.tests.filter((r) => r.passed).length ?? 0);
  const total = $derived(outcome?.tests.length ?? 0);
  const previewSrc = $derived.by(() => {
    if (!response) return "";
    if (response.body_base64) return `data:${contentType.split(";")[0]};base64,${response.body_base64}`;
    if (isImage) return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(response.body)}`;
    return "";
  });

  // Resultado com testes: abre na aba de testes se algum falhou. Modo padrão por tipo.
  $effect(() => {
    if (outcome && total && passed < total) tab = "tests";
  });
  $effect(() => {
    void outcome;
    if (mode === "preview" && !canPreview) mode = "pretty";
    if (mode === "tree" && !isJson) mode = "pretty";
    if (binary && canPreview) mode = "preview";
  });

  let filterInput = $state<HTMLInputElement | null>(null);

  // Comandos da paleta (Palette.svelte → "raven:response").
  $effect(() => {
    const on = async (e: Event) => {
      const d = (e as CustomEvent<{ mode?: Mode; focus?: string; save?: boolean }>).detail;
      if (!response) return;
      tab = "body";
      if (d.mode) mode = d.mode;
      if (d.focus === "filter" && isJson) {
        if (mode !== "pretty" && mode !== "tree") mode = "pretty";
        setTimeout(() => filterInput?.focus());
      }
      if (d.focus === "search") {
        if (mode !== "pretty" && mode !== "raw") mode = "pretty";
        setTimeout(() => editor?.openSearch());
      }
      if (d.save) saveToFile();
    };
    window.addEventListener("raven:response", on);
    return () => window.removeEventListener("raven:response", on);
  });

  async function copyBody() {
    await navigator.clipboard.writeText(shownBody);
    copied = true;
    setTimeout(() => (copied = false), 1200);
  }

  async function saveToFile() {
    if (!response) return;
    const ext = isJson ? "json" : isHtml ? "html" : (contentType.split("/")[1]?.split(";")[0] ?? "txt");
    const path = await saveDialog({ title: t("Salvar resposta"), defaultPath: `resposta.${ext}` });
    if (!path) return;
    await store.attempt(
      () => api.saveFile(path, response.body_base64 ? null : shownBody, response.body_base64 ?? null),
      t("Salvo em {path}", { path }),
    );
  }

  async function saveVar(name: string, value: string) {
    const env = store.activeEnv;
    if (!env) return;
    const key = await store.ask(t("Nome da variável no ambiente \"{env}\"", { env }), name, t("Guardar"));
    if (!key) return;
    await store.attempt(async () => {
      const e = await api.readEnvironment(env);
      const existing = e.variables.find((v) => v.key === key);
      if (existing) existing.value = value;
      else e.variables.push({ key, value, secret: /token|secret|senha|password|key/i.test(key) });
      await api.saveEnvironment(e);
    }, t("{var} guardada no ambiente \"{env}\"", { var: `{{${key}}}`, env }));
  }

  function addTest(expr: string, value: unknown) {
    const lit = JSON.stringify(value);
    const matcher = value !== null && typeof value === "object" ? `toEqual(${lit})` : `toBe(${lit})`;
    const name = expr.replace(/^res\.json\(\)\.?/, "") || "corpo";
    onAddTest?.(`test(${JSON.stringify(`${name} confere`)}, () => expect(${expr}).${matcher});`);
  }
</script>

<section class="response" data-testid="response-panel" aria-busy={sending}>
  {#if sending}
    <div class="sending" class:over={!!outcome}>
      <span class="spinner" aria-hidden="true"></span>
      <span>{t("Enviando…")} <span class="mono">{(elapsed / 1000).toFixed(1)}s</span></span>
      {#if onCancel}<button class="btn danger" onclick={onCancel} data-testid="response-cancel"><Icon name="stop" size={14} />{t("Cancelar")}</button>{/if}
    </div>
  {/if}
  {#if !outcome}
    {#if !sending}
      <div class="placeholder">
        <Icon name="send" size={34} />
        <p>{t("A resposta aparece aqui.")}</p>
        <p class="keys"><kbd>Ctrl</kbd> <kbd>Enter</kbd> {t("envia")} · <kbd>Ctrl</kbd> <kbd>S</kbd> {t("salva")} · <kbd>Ctrl</kbd> <kbd>K</kbd> {t("comandos")}</p>
      </div>
    {/if}
  {:else}
    <header class="meta">
      {#if response}
        <span class="status {statusClass(response.status)}" data-testid="response-status">
          {response.status}
          {response.status_text}
        </span>
        <span class="chip" title={t("Tempo até o corpo inteiro chegar")} data-testid="response-time"><Icon name="clock" size={13} />{formatTime(response.elapsed_ms)}</span>
        <span class="chip" title={t("Tamanho do corpo")} data-testid="response-size"><Icon name="database" size={13} />{formatSize(response.size)}</span>
      {:else}
        <span class="status server-error" data-testid="response-status">{t("Sem resposta")}</span>
      {/if}
      {#if total}
        <button class="tests-badge" class:fail={passed < total} onclick={() => (tab = "tests")} data-testid="response-tests-summary">
          <Icon name={passed < total ? "x-circle" : "check-circle"} size={13} />{t("{passed}/{total} testes", { passed, total })}
        </button>
      {/if}
      {#if outcome.environment}<span class="chip"><Icon name="globe" size={13} />{outcome.environment}</span>{/if}
      <span class="spacer"></span>
      {#if response && canSaveExample}
        <button class="btn ghost small" onclick={onSaveExample} title={t("O mock server passa a responder com ela")} data-testid="response-save-example"><Icon name="plus-circle" size={14} />{t("Salvar como exemplo")}</button>
      {/if}
    </header>

    {#if outcome.error}
      <div class="error" role="alert" data-testid="response-error"><Icon name="warning" size={15} /><span>{tError(outcome.error)}</span></div>
    {/if}

    <div class="tabs" role="tablist">
      <button role="tab" aria-selected={tab === "body"} onclick={() => (tab = "body")} data-testid="response-tab-body">{t("Corpo")}</button>
      <button role="tab" aria-selected={tab === "headers"} onclick={() => (tab = "headers")} data-testid="response-tab-headers">
        Headers{#if response}<span class="count">{response.headers.length}</span>{/if}
      </button>
      <button role="tab" aria-selected={tab === "tests"} onclick={() => (tab = "tests")} data-testid="response-tab-tests">
        {t("Testes")}{#if total}<span class="count">{passed}/{total}</span>{/if}
      </button>
      <button role="tab" aria-selected={tab === "console"} onclick={() => (tab = "console")} data-testid="response-tab-console">
        Console{#if outcome.logs.length}<span class="count">{outcome.logs.length}</span>{/if}
      </button>
      <button role="tab" aria-selected={tab === "sent"} onclick={() => (tab = "sent")} data-testid="response-tab-sent">{t("Enviada")}</button>
    </div>

    <div class="content">
      {#if tab === "body"}
        {#if response?.body || response?.body_base64}
          <div class="body-bar">
            <div class="segmented" role="radiogroup" aria-label={t("Como mostrar o corpo")}>
              <button role="radio" aria-checked={mode === "pretty"} disabled={binary} onclick={() => (mode = "pretty")} data-testid="body-view-pretty">{t("Formatado")}</button>
              {#if isJson}<button role="radio" aria-checked={mode === "tree"} onclick={() => (mode = "tree")} data-testid="body-view-tree">{t("Árvore")}</button>{/if}
              <button role="radio" aria-checked={mode === "raw"} disabled={binary} onclick={() => (mode = "raw")} data-testid="body-view-raw">{t("Bruto")}</button>
              {#if canPreview}<button role="radio" aria-checked={mode === "preview"} onclick={() => (mode = "preview")} data-testid="body-view-preview">{t("Prévia")}</button>{/if}
            </div>
            {#if isJson && mode !== "raw" && mode !== "preview"}
              <label class="filter" class:bad={!!filtered.error}>
                <Icon name="funnel" size={13} />
                <input bind:this={filterInput} bind:value={filter} placeholder={t("Filtrar: $.data[0].id  ·  .itens[].nome  ·  $..id")} spellcheck="false" data-testid="body-filter" />
                {#if filter}
                  <span class="fcount">{filtered.error ? t("inválido") : tn(filtered.count ?? 0, "{n} achado", "{n} achados")}</span>
                  <button class="clear" onclick={() => (filter = "")} aria-label={t("Limpar filtro")}><Icon name="x" size={12} /></button>
                {/if}
              </label>
            {/if}
            <span class="spacer"></span>
            {#if mode === "pretty" || mode === "raw"}
              <button class="icon" title={t("Buscar (Ctrl+F)")} onclick={() => editor?.openSearch()} data-testid="response-search"><Icon name="search" size={15} /></button>
            {/if}
            <button class="icon" title={copied ? t("Copiado") : t("Copiar")} onclick={copyBody} disabled={binary} data-testid="response-copy"><Icon name={copied ? "check" : "copy"} size={15} /></button>
            <button class="icon" title={t("Salvar em arquivo")} onclick={saveToFile} data-testid="response-save-file"><Icon name="save" size={15} /></button>
          </div>
          {#if mode === "tree" && isJson}
            <div class="tree" role="tree" data-sensitive data-testid="response-tree">
              {#if treeView.value === undefined}
                <p class="empty">{t("O filtro não achou nada.")}</p>
              {:else}
                <JsonTree value={treeView.value} prefix={treeView.prefix} onFilter={(p) => (filter = p)} onSaveVar={saveVar} onAddTest={addTest} />
              {/if}
            </div>
          {:else if mode === "preview"}
            <div class="preview" data-sensitive data-testid="response-preview">
              {#if isHtml && !binary}
                <iframe title={t("Prévia da resposta")} sandbox="" srcdoc={response.body}></iframe>
              {:else if isPdf}
                <iframe title={t("Prévia do PDF")} src={previewSrc}></iframe>
              {:else}
                <div class="img"><img src={previewSrc} alt={t("Imagem da resposta")} /></div>
              {/if}
            </div>
          {:else if binary}
            <p class="empty">{t("Corpo binário ({type}, {size}). Use “Salvar em arquivo”.", { type: contentType || t("sem tipo"), size: formatSize(response.size) })}</p>
          {:else}
            {#key shownBody}
              <div class="body-wrap" data-sensitive>
                <CodeEditor bind:this={editor} value={shownBody} language={isJson ? "json" : "text"} readonly testid="response-body" />
              </div>
            {/key}
          {/if}
        {:else}
          <p class="empty">{response ? t("Resposta sem corpo.") : "—"}</p>
        {/if}
      {:else if tab === "headers"}
        {#if response}
          <table class="mono kv" data-testid="response-headers" data-sensitive>
            <tbody>
              {#each response.headers as h, i (i)}
                <tr><th>{h.name}</th><td>{h.value}</td></tr>
              {/each}
            </tbody>
          </table>
        {/if}
      {:else if tab === "tests"}
        {#if total}
          <ul class="tests" data-testid="response-tests">
            {#each outcome.tests as tr, i (i)}
              <li class:fail={!tr.passed} data-testid="test-result-{i}">
                <span class="mark"><Icon name={tr.passed ? "check-circle" : "x-circle"} size={16} /></span>
                <span class="tname">{tr.name}</span>
                {#if tr.error && !tr.passed}<span class="terr mono">{tr.error}</span>{/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="empty">{t("Nenhum teste. Use")} <code>expect(res.status).toBe(200)</code> {t("no pós-script, ou “Criar teste” num valor da Árvore.")}</p>
        {/if}
      {:else if tab === "console"}
        {#if outcome.logs.length}
          <pre class="mono logs" data-testid="response-logs">{outcome.logs.join("\n")}</pre>
        {:else}
          <p class="empty">{t("Nada no console. Use")} <code>console.log()</code> {t("nos scripts.")}</p>
        {/if}
      {:else if outcome.sent}
        <div class="sent" data-sensitive>
          <p class="mono"><strong>{outcome.sent.method}</strong> <span data-testid="sent-url">{outcome.sent.url}</span></p>
          <table class="mono kv">
            <tbody>
              {#each Object.entries(outcome.sent.headers) as [k, v] (k)}
                <tr><th>{k}</th><td>{v}</td></tr>
              {/each}
            </tbody>
          </table>
          {#if outcome.sent.body}<pre class="mono">{outcome.sent.body}</pre>{/if}
        </div>
      {:else}
        <p class="empty">{t("A requisição não chegou a sair.")}</p>
      {/if}
    </div>
  {/if}
</section>

<style>
  .response {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    background: var(--surface);
  }

  .sending {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 28px;
    color: var(--muted);
  }

  .sending.over {
    position: absolute;
    inset: 0;
    z-index: 5;
    background: color-mix(in srgb, var(--surface) 80%, transparent);
    backdrop-filter: blur(1px);
  }

  .spinner {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    animation: spin 0.7s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .placeholder {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    color: var(--faint);
    text-align: center;
  }

  .placeholder p {
    margin: 6px 0 0;
    color: var(--muted);
  }

  .placeholder .keys {
    font-size: 12px;
    color: var(--faint);
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
    min-height: 44px;
  }

  .status {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    font-size: 12.5px;
    padding: 3px 10px;
    border-radius: 6px;
    background: color-mix(in srgb, currentColor 14%, transparent);
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--surface-2);
  }

  .tests-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: 0;
    font-size: 12px;
    font-weight: 600;
    padding: 3px 8px;
    border-radius: 6px;
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 14%, transparent);
  }

  .tests-badge.fail {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 14%, transparent);
  }

  .btn.small {
    height: 26px;
    padding: 0 8px;
    font-size: 12.5px;
  }

  .spacer {
    flex: 1;
  }

  .error {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin: 10px 12px 0;
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--danger) 50%, transparent);
    background: color-mix(in srgb, var(--danger) 10%, transparent);
    border-radius: var(--radius);
    color: var(--danger);
    font-family: var(--mono);
    font-size: 12.5px;
    word-break: break-word;
  }

  .content {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    container-type: inline-size;
  }

  /* Painel estreito: o filtro desce para uma linha só dele. */
  @container (max-width: 560px) {
    .filter {
      order: 3;
      flex-basis: 100%;
    }

    .body-bar .spacer {
      flex: 1;
    }
  }

  .body-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 8px 8px 0;
  }

  .body-bar .segmented button {
    padding: 3px 10px;
    font-size: 12px;
  }

  .body-bar .segmented button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .filter {
    flex: 1 1 240px;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--faint);
  }

  .filter:focus-within {
    border-color: var(--accent);
  }

  .filter.bad {
    border-color: var(--danger);
  }

  .filter input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: none;
    font-family: var(--mono);
    font-size: 12px;
    color: var(--text);
  }

  .fcount {
    font-size: 11px;
    white-space: nowrap;
  }

  .clear {
    display: inline-flex;
    border: 0;
    background: none;
    color: var(--muted);
    padding: 2px;
  }

  .body-wrap {
    flex: 1;
    display: flex;
    min-height: 0;
    padding: 8px;
  }

  .tree {
    flex: 1;
    overflow: auto;
    margin: 8px;
    padding: 8px 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .preview {
    flex: 1;
    display: flex;
    min-height: 0;
    padding: 8px;
  }

  .preview iframe {
    flex: 1;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: #fff;
  }

  .img {
    flex: 1;
    display: grid;
    place-items: center;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: repeating-conic-gradient(var(--surface-2) 0% 25%, var(--surface) 0% 50%) 50% / 20px 20px;
  }

  .img img {
    max-width: 100%;
    max-height: 100%;
  }

  .kv {
    border-collapse: collapse;
    width: 100%;
    user-select: text;
    font-size: 12.5px;
  }

  .kv th,
  .kv td {
    text-align: left;
    vertical-align: top;
    padding: 6px 12px;
    border-bottom: 1px solid var(--border);
    word-break: break-all;
  }

  .kv th {
    font-weight: 500;
    color: var(--syn-property);
    width: 32%;
  }

  .tests {
    list-style: none;
    margin: 0;
    padding: 8px 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .tests li {
    display: grid;
    grid-template-columns: 20px 1fr;
    gap: 2px 8px;
    padding: 6px 8px;
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--ok) 6%, transparent);
  }

  .tests li.fail {
    background: color-mix(in srgb, var(--danger) 8%, transparent);
  }

  .mark {
    display: inline-flex;
    color: var(--ok);
  }

  .tests li.fail .mark {
    color: var(--danger);
  }

  .terr {
    grid-column: 2;
    color: var(--danger);
    font-size: 12px;
  }

  .logs,
  .sent pre {
    margin: 0;
    padding: 12px;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }

  .sent p {
    margin: 12px;
    word-break: break-all;
  }

  code {
    font-family: var(--mono);
    font-size: 12px;
    padding: 1px 5px;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--surface-2);
  }
</style>
