<script lang="ts">
  import { onMount } from "svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import KeyValueEditor from "./KeyValueEditor.svelte";
  import ResponseView from "./ResponseView.svelte";
  import { store, isDirty, type Tab } from "$lib/store.svelte";
  import { api, pickAnyFile } from "$lib/api";
  import { methodColor, parentOf, prettyJson } from "$lib/format";
  import { METHODS, type BodyMode } from "$lib/types";

  let { tab }: { tab: Tab } = $props();

  let urlInput = $state<HTMLInputElement | null>(null);
  onMount(() => {
    // Aba nova e vazia: já dá para digitar a URL.
    if (!tab.path && !tab.url) urlInput?.focus();
  });

  type Section = "headers" | "body" | "scripts" | "examples";
  let section = $state<Section>("headers");
  let scriptPhase = $state<"pre" | "post">("post");

  const headerCount = $derived(tab.headers.filter((h) => h.key.trim()).length);
  const scriptCount = $derived((tab.pre.trim() ? 1 : 0) + (tab.post.trim() ? 1 : 0));
  const dirty = $derived(isDirty(tab));

  const BODY_MODES: [BodyMode, string][] = [
    ["none", "Nenhum"],
    ["json", "JSON"],
    ["text", "Texto"],
    ["form", "Form"],
    ["multipart", "Multipart"],
  ];

  $effect(() => {
    // Sempre uma linha vazia no fim do multipart.
    const last = tab.multipart[tab.multipart.length - 1];
    if (!last || last.key !== "" || last.value !== "") tab.multipart.push({ key: "", value: "", file: false });
  });

  async function save() {
    if (tab.path) return store.saveTab(tab);
    const folder = await store.ask("Salvar em qual pasta? (vazio = raiz)", "", "Salvar");
    if (folder === null) return;
    await store.saveTab(tab, folder === "/" ? "" : folder);
  }

  async function saveExample() {
    const r = tab.outcome?.response;
    if (!r || !tab.path) return;
    const name = await store.ask("Nome do exemplo", r.status >= 400 ? `erro ${r.status}` : "sucesso", "Salvar");
    if (!name) return;
    const headers: Record<string, string> = {};
    for (const h of r.headers) {
      if (h.name.toLowerCase() === "content-type") headers["Content-Type"] = h.value;
    }
    const req = await store.attempt(
      () => api.saveExample(tab.path!, { name, status: r.status, headers, body: r.body }),
      `Exemplo "${name}" salvo. O mock já responde com ele.`,
    );
    if (req) {
      tab.examples = req.examples ?? [];
      tab.saved = JSON.stringify({ ...JSON.parse(tab.saved || "{}"), examples: tab.examples });
    }
  }

  async function pickPartFile(i: number) {
    const f = await pickAnyFile("Escolher arquivo");
    if (f) {
      tab.multipart[i].value = f;
      tab.multipart[i].file = true;
    }
  }
</script>

<div class="editor" data-testid="request-editor">
  <div class="title-row">
    <input class="name" bind:value={tab.name} spellcheck="false" aria-label="Nome da requisição" data-testid="request-name" />
    <span class="path" data-sensitive data-testid="request-path">
      {tab.path ?? "avulsa, não salva"}
    </span>
    <span class="spacer"></span>
    {#if tab.path}
      <button class="btn" onclick={() => store.runTarget(tab.path!)} title="Roda os scripts e testes desta requisição" data-testid="request-run">Testar</button>
    {/if}
    <button class="btn" onclick={save} disabled={!!tab.path && !dirty} title="Ctrl+S" data-testid="save-button">
      {tab.path ? "Salvar" : "Salvar…"}
    </button>
  </div>

  <form
    class="line"
    onsubmit={(e) => {
      e.preventDefault();
      store.send(tab);
    }}
  >
    <select class="field method" style:color={methodColor(tab.method)} bind:value={tab.method} aria-label="Método" data-testid="method-select">
      {#each METHODS as m (m)}<option value={m}>{m}</option>{/each}
    </select>
    <input
      class="field mono url"
      bind:this={urlInput}
      bind:value={tab.url}
      placeholder={"{{base_url}}/recurso"}
      spellcheck="false"
      autocomplete="off"
      aria-label="URL"
      data-testid="url-input"
    />
    <button class="btn primary send" type="submit" disabled={tab.sending || !tab.url.trim()} data-testid="send-button">
      {tab.sending ? "Enviando…" : "Enviar"}
    </button>
  </form>

  <div class="split">
    <section class="request">
      <div class="tabs" role="tablist">
        <button role="tab" aria-selected={section === "headers"} onclick={() => (section = "headers")} data-testid="tab-headers">
          Headers{#if headerCount}<span class="count">{headerCount}</span>{/if}
        </button>
        <button role="tab" aria-selected={section === "body"} onclick={() => (section = "body")} data-testid="tab-body">
          Corpo{#if tab.bodyMode !== "none"}<span class="count">{tab.bodyMode}</span>{/if}
        </button>
        <button role="tab" aria-selected={section === "scripts"} onclick={() => (section = "scripts")} data-testid="tab-scripts">
          Scripts{#if scriptCount}<span class="count">{scriptCount}</span>{/if}
        </button>
        <button role="tab" aria-selected={section === "examples"} onclick={() => (section = "examples")} data-testid="tab-examples">
          Exemplos{#if tab.examples.length}<span class="count">{tab.examples.length}</span>{/if}
        </button>
      </div>

      {#if section === "headers"}
        <div data-sensitive><KeyValueEditor bind:rows={tab.headers} testid="header" /></div>
        {#if tab.path && parentOf(tab.path)}
          <p class="hint">Headers da pasta entram quando a requisição não define o mesmo nome.</p>
        {/if}
      {:else if section === "body"}
        <div class="pane">
          <div class="bar">
            <div class="segmented" role="radiogroup" aria-label="Tipo do corpo">
              {#each BODY_MODES as [value, label] (value)}
                <button type="button" role="radio" aria-checked={tab.bodyMode === value} onclick={() => (tab.bodyMode = value)} data-testid="body-mode-{value}">{label}</button>
              {/each}
            </div>
            {#if tab.bodyMode === "json"}
              <button class="btn" onclick={() => (tab.bodyText = prettyJson(tab.bodyText))} data-testid="body-format">Formatar</button>
            {/if}
          </div>
          {#if tab.bodyMode === "none"}
            <p class="empty">Esta requisição não envia corpo.</p>
          {:else if tab.bodyMode === "json" || tab.bodyMode === "text"}
            {#key tab.id + tab.bodyMode}
              <CodeEditor bind:value={tab.bodyText} language={tab.bodyMode === "json" ? "json" : "text"} placeholder={tab.bodyMode === "json" ? '{ "name": "Ana" }' : ""} testid="body-input" />
            {/key}
          {:else if tab.bodyMode === "form"}
            <KeyValueEditor bind:rows={tab.form} testid="form" />
          {:else}
            <div class="parts" data-testid="multipart">
              {#each tab.multipart as part, i (i)}
                <div class="part">
                  <input class="field mono" placeholder="Nome" bind:value={part.key} data-testid="multipart-key-{i}" />
                  <input class="field mono" placeholder={part.file ? "Caminho do arquivo" : "Valor"} bind:value={part.value} data-testid="multipart-value-{i}" />
                  <label class="check"><input type="checkbox" bind:checked={part.file} data-testid="multipart-file-{i}" /> arquivo</label>
                  <button class="icon" title="Escolher arquivo" onclick={() => pickPartFile(i)} data-testid="multipart-pick-{i}">…</button>
                  <button class="icon" title="Remover" disabled={i === tab.multipart.length - 1} onclick={() => tab.multipart.splice(i, 1)} data-testid="multipart-remove-{i}">×</button>
                </div>
              {/each}
              <p class="hint">Caminho relativo vale a partir da pasta do workspace.</p>
            </div>
          {/if}
        </div>
      {:else if section === "scripts"}
        <div class="pane">
          <div class="bar">
            <div class="segmented" role="radiogroup" aria-label="Momento do script">
              <button type="button" role="radio" aria-checked={scriptPhase === "pre"} onclick={() => (scriptPhase = "pre")} data-testid="script-pre">
                Antes{#if tab.pre.trim()} •{/if}
              </button>
              <button type="button" role="radio" aria-checked={scriptPhase === "post"} onclick={() => (scriptPhase = "post")} data-testid="script-post">
                Depois{#if tab.post.trim()} •{/if}
              </button>
            </div>
            <span class="hint inline">
              {scriptPhase === "pre" ? "req, env, vars, console" : "res, expect, test, env, vars, console · pm.* funciona"}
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
                <li>
                  <span class="ex-status">{ex.status}</span>
                  <span class="ex-name">{ex.name}</span>
                  <span class="ex-size">{ex.body.length} caracteres</span>
                  <button class="icon" title="Remover exemplo" onclick={() => tab.examples.splice(i, 1)} data-testid="example-remove-{i}">×</button>
                </li>
              {/each}
            </ul>
            <p class="hint">O mock server responde com o primeiro exemplo. O header <code>X-Raven-Example</code> escolhe outro.</p>
          {:else}
            <p class="empty">Sem exemplos. Envie a requisição e use “Salvar como exemplo” na resposta.</p>
          {/if}
        </div>
      {/if}
    </section>

    <ResponseView outcome={tab.outcome} sending={tab.sending} canSaveExample={!!tab.path} onSaveExample={saveExample} />
  </div>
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
    gap: 8px;
    padding: 10px 12px 0;
  }

  .name {
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: none;
    font-weight: 600;
    font-size: 15px;
    padding: 4px 6px;
    min-width: 0;
    width: 30ch;
  }

  .name:hover,
  .name:focus {
    border-color: var(--border);
  }

  .path {
    color: var(--muted);
    font-size: 12.5px;
    font-family: var(--mono);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .spacer {
    flex: 1;
  }

  .line {
    display: flex;
    gap: 8px;
    padding: 10px 12px 12px;
  }

  .method {
    font-weight: 700;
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

  @media (max-width: 1100px) {
    .split {
      grid-template-columns: 1fr;
      grid-template-rows: minmax(0, 1fr) minmax(0, 1fr);
    }
    .request {
      border-right: 0 !important;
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
    grid-template-columns: 44px 1fr auto 28px;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .ex-status {
    font-family: var(--mono);
    font-weight: 700;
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
