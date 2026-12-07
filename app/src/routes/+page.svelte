<script lang="ts">
  import KeyValueEditor from "$lib/components/KeyValueEditor.svelte";
  import ResponseView from "$lib/components/ResponseView.svelte";
  import {
    loadRequest,
    pickFileToOpen,
    pickFileToSave,
    saveRequest,
    sendRequest,
  } from "$lib/api";
  import { baseName, fileNameFor, prettyJson } from "$lib/format";
  import { METHODS, type BodyMode, type Request, type Response, type Row, type Scripts } from "$lib/types";

  // Requisição em edição
  let name = $state("Nova requisição");
  let method = $state("GET");
  let url = $state("");
  let headers = $state<Row[]>([]);
  let bodyMode = $state<BodyMode>("none");
  let bodyText = $state("");
  let scripts: Scripts | undefined; // vem do arquivo e volta igual (fase 5)

  // Arquivo
  let path = $state<string | null>(null);
  let savedSnapshot = $state(JSON.stringify(currentRequest()));
  let fileError = $state<string | null>(null);

  // Resposta
  let response = $state<Response | null>(null);
  let sendError = $state<string | null>(null);
  let sending = $state(false);

  let tab = $state<"headers" | "body">("headers");

  const dirty = $derived(JSON.stringify(currentRequest()) !== savedSnapshot);
  const headerCount = $derived(headers.filter((h) => h.key.trim()).length);
  const methodVar = $derived(
    ["get", "post", "put", "patch", "delete"].includes(method.toLowerCase())
      ? `var(--${method.toLowerCase()})`
      : "var(--other)",
  );

  function currentRequest(): Request {
    const req: Request = {
      name,
      method,
      url,
      headers: Object.fromEntries(
        headers.filter((h) => h.key.trim()).map((h) => [h.key.trim(), h.value]),
      ),
    };
    if (bodyMode === "json") req.body = { json: bodyText };
    if (bodyMode === "text") req.body = { text: bodyText };
    if (scripts) req.scripts = scripts;
    return req;
  }

  function applyRequest(req: Request) {
    name = req.name;
    method = req.method.toUpperCase();
    url = req.url;
    headers = Object.entries(req.headers ?? {}).map(([key, value]) => ({ key, value }));
    if (req.body?.json != null) {
      bodyMode = "json";
      bodyText = req.body.json;
    } else if (req.body?.text != null) {
      bodyMode = "text";
      bodyText = req.body.text;
    } else {
      bodyMode = "none";
      bodyText = "";
    }
    scripts = req.scripts;
    response = null;
    sendError = null;
  }

  async function send() {
    if (sending || !url.trim()) return;
    sending = true;
    sendError = null;
    try {
      response = await sendRequest(currentRequest());
    } catch (e) {
      response = null;
      sendError = String(e);
    } finally {
      sending = false;
    }
  }

  async function open() {
    if (dirty && !confirm("Há alterações não salvas. Abrir outro arquivo mesmo assim?")) return;
    fileError = null;
    const picked = await pickFileToOpen();
    if (!picked) return;
    try {
      applyRequest(await loadRequest(picked));
      path = picked;
      savedSnapshot = JSON.stringify(currentRequest());
    } catch (e) {
      fileError = String(e);
    }
  }

  async function save(asNew = false) {
    fileError = null;
    const target = !path || asNew ? await pickFileToSave(fileNameFor(name)) : path;
    if (!target) return;
    try {
      const req = currentRequest();
      await saveRequest(target, req);
      path = target;
      savedSnapshot = JSON.stringify(req);
    } catch (e) {
      fileError = String(e);
    }
  }

  function newRequest() {
    if (dirty && !confirm("Há alterações não salvas. Descartar?")) return;
    applyRequest({ name: "Nova requisição", method: "GET", url: "", headers: {} });
    path = null;
    fileError = null;
    savedSnapshot = JSON.stringify(currentRequest());
  }

  function formatBody() {
    bodyText = prettyJson(bodyText);
  }

  function onKeydown(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (!mod) return;
    const key = e.key.toLowerCase();
    if (key === "enter") send();
    else if (key === "s") save(e.shiftKey);
    else if (key === "o") open();
    else if (key === "n") newRequest();
    else return;
    e.preventDefault();
  }

  $effect(() => {
    document.title = `${dirty ? "• " : ""}${path ? baseName(path) : name} — Raven`;
  });
</script>

<svelte:window onkeydown={onKeydown} />

<div class="app">
  <header class="top">
    <input
      class="name"
      bind:value={name}
      spellcheck="false"
      aria-label="Nome da requisição"
      data-testid="request-name"
    />
    <span class="path" title={path ?? ""} data-testid="file-path">
      {#if path}{baseName(path)}{:else}não salvo{/if}{#if dirty}<span class="dot" title="Alterações não salvas"> •</span>{/if}
    </span>
    <span class="spacer"></span>
    <button class="btn" onclick={newRequest} title="Ctrl+N" data-testid="new-button">Nova</button>
    <button class="btn" onclick={open} title="Ctrl+O" data-testid="open-button">Abrir</button>
    <button class="btn" onclick={() => save()} title="Ctrl+S (Ctrl+Shift+S salva como)" data-testid="save-button">
      Salvar
    </button>
  </header>

  {#if fileError}
    <div class="file-error" role="alert" data-testid="file-error">
      {fileError}
      <button onclick={() => (fileError = null)} aria-label="Fechar">×</button>
    </div>
  {/if}

  <form
    class="line"
    onsubmit={(e) => {
      e.preventDefault();
      send();
    }}
  >
    <select
      class="field method"
      style:color={methodVar}
      bind:value={method}
      aria-label="Método"
      data-testid="method-select"
    >
      {#each METHODS as m (m)}<option value={m}>{m}</option>{/each}
    </select>
    <input
      class="field mono url"
      bind:value={url}
      placeholder="https://api.exemplo.com/recurso  ou  {'{{base_url}}'}/recurso"
      spellcheck="false"
      autocomplete="off"
      aria-label="URL"
      data-testid="url-input"
    />
    <button class="btn primary send" type="submit" disabled={sending || !url.trim()} data-testid="send-button">
      {sending ? "Enviando…" : "Enviar"}
    </button>
  </form>

  <main class="split">
    <section class="request">
      <div class="tabs" role="tablist">
        <button role="tab" aria-selected={tab === "headers"} onclick={() => (tab = "headers")} data-testid="tab-headers">
          Headers{#if headerCount}<span class="count">{headerCount}</span>{/if}
        </button>
        <button role="tab" aria-selected={tab === "body"} onclick={() => (tab = "body")} data-testid="tab-body">
          Corpo{#if bodyMode !== "none"}<span class="count">{bodyMode === "json" ? "JSON" : "texto"}</span>{/if}
        </button>
      </div>

      {#if tab === "headers"}
        <KeyValueEditor bind:rows={headers} testid="header" />
      {:else}
        <div class="body-editor">
          <div class="body-bar">
            <div class="segmented" role="radiogroup" aria-label="Tipo do corpo">
              {#each [["none", "Nenhum"], ["json", "JSON"], ["text", "Texto"]] as [value, label] (value)}
                <button
                  type="button"
                  role="radio"
                  aria-checked={bodyMode === value}
                  onclick={() => (bodyMode = value as BodyMode)}
                  data-testid="body-mode-{value}">{label}</button
                >
              {/each}
            </div>
            {#if bodyMode === "json"}
              <button class="btn" onclick={formatBody} data-testid="body-format">Formatar</button>
            {/if}
          </div>
          {#if bodyMode === "none"}
            <p class="empty">Esta requisição não envia corpo.</p>
          {:else}
            <textarea
              class="mono"
              bind:value={bodyText}
              spellcheck="false"
              placeholder={bodyMode === "json" ? '{ "name": "Ana" }' : ""}
              aria-label="Corpo da requisição"
              data-testid="body-input"
            ></textarea>
          {/if}
        </div>
      {/if}
    </section>

    <ResponseView {response} error={sendError} {sending} />
  </main>
</div>

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
  }

  .name {
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: none;
    font-weight: 600;
    font-size: 15px;
    padding: 4px 6px;
    min-width: 0;
    width: 28ch;
  }

  .name:hover,
  .name:focus {
    border-color: var(--border);
  }

  .path {
    color: var(--muted);
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dot {
    color: var(--accent);
  }

  .spacer {
    flex: 1;
  }

  .file-error {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 12px;
    color: var(--danger);
    border-bottom: 1px solid var(--border);
    font-size: 13px;
  }

  .file-error button {
    border: 0;
    background: none;
    color: inherit;
    font-size: 16px;
  }

  .line {
    display: flex;
    gap: 8px;
    padding: 12px;
  }

  .method {
    font-weight: 600;
    width: 110px;
  }

  .method option {
    color: var(--text);
  }

  .url {
    flex: 1;
  }

  .send {
    min-width: 96px;
  }

  .split {
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    min-height: 0;
    border-top: 1px solid var(--border);
  }

  @media (max-width: 900px) {
    .split {
      grid-template-columns: 1fr;
      grid-template-rows: minmax(0, 1fr) minmax(0, 1fr);
    }
    .request {
      border-right: 0;
      border-bottom: 1px solid var(--border);
    }
  }

  .request {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: auto;
    border-right: 1px solid var(--border);
  }

  .body-editor {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    padding: 12px;
    gap: 10px;
  }

  .body-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .segmented {
    display: inline-flex;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }

  .segmented button {
    border: 0;
    background: var(--surface);
    padding: 5px 12px;
    color: var(--muted);
  }

  .segmented button + button {
    border-left: 1px solid var(--border);
  }

  .segmented button[aria-checked="true"] {
    background: var(--surface-2);
    color: var(--text);
    font-weight: 600;
  }

  textarea {
    flex: 1;
    min-height: 160px;
    resize: none;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    line-height: 1.5;
    tab-size: 2;
  }

  .empty {
    color: var(--muted);
  }
</style>
