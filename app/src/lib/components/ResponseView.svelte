<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import type { SendOutcome } from "$lib/types";
  import { formatSize, formatTime, prettyJson, statusClass } from "$lib/format";

  let {
    outcome,
    sending,
    canSaveExample,
    onSaveExample,
  }: {
    outcome: SendOutcome | null;
    sending: boolean;
    canSaveExample: boolean;
    onSaveExample: () => void;
  } = $props();

  type Tab = "body" | "headers" | "tests" | "console" | "sent";
  let tab = $state<Tab>("body");
  let copied = $state(false);

  const response = $derived(outcome?.response ?? null);
  const contentType = $derived(
    response?.headers.find((h) => h.name.toLowerCase() === "content-type")?.value ?? "",
  );
  const isJson = $derived(contentType.includes("json"));
  const shownBody = $derived(response ? (isJson ? prettyJson(response.body) : response.body) : "");
  const passed = $derived(outcome?.tests.filter((t) => t.passed).length ?? 0);
  const total = $derived(outcome?.tests.length ?? 0);

  // Resultado com testes: abre na aba de testes se algum falhou.
  $effect(() => {
    if (outcome && total && passed < total) tab = "tests";
  });

  async function copyBody() {
    await navigator.clipboard.writeText(shownBody);
    copied = true;
    setTimeout(() => (copied = false), 1200);
  }
</script>

<section class="response" data-testid="response-panel" aria-busy={sending}>
  {#if !outcome}
    {#if sending}
      <p class="empty">Enviando…</p>
    {:else}
      <p class="empty">A resposta aparece aqui. <kbd>Ctrl</kbd> + <kbd>Enter</kbd> envia.</p>
    {/if}
  {:else}
    <header class="meta">
      {#if response}
        <span class="status {statusClass(response.status)}" data-testid="response-status">
          {response.status}
          {response.status_text}
        </span>
        <span class="stat" data-testid="response-time">{formatTime(response.elapsed_ms)}</span>
        <span class="stat" data-testid="response-size">{formatSize(response.size)}</span>
      {:else}
        <span class="status server-error" data-testid="response-status">Sem resposta</span>
      {/if}
      {#if total}
        <span class="tests-badge" class:fail={passed < total} data-testid="response-tests-summary">
          {passed}/{total} testes
        </span>
      {/if}
      {#if outcome.environment}<span class="stat">ambiente {outcome.environment}</span>{/if}
      {#if sending}<span class="stat">enviando…</span>{/if}
      <span class="spacer"></span>
      {#if response && canSaveExample}
        <button class="link" onclick={onSaveExample} data-testid="response-save-example">Salvar como exemplo</button>
      {/if}
    </header>

    {#if outcome.error}
      <div class="error" role="alert" data-testid="response-error">{outcome.error}</div>
    {/if}

    <div class="tabs" role="tablist">
      <button role="tab" aria-selected={tab === "body"} onclick={() => (tab = "body")} data-testid="response-tab-body">Corpo</button>
      <button role="tab" aria-selected={tab === "headers"} onclick={() => (tab = "headers")} data-testid="response-tab-headers">
        Headers{#if response}<span class="count">{response.headers.length}</span>{/if}
      </button>
      <button role="tab" aria-selected={tab === "tests"} onclick={() => (tab = "tests")} data-testid="response-tab-tests">
        Testes{#if total}<span class="count">{passed}/{total}</span>{/if}
      </button>
      <button role="tab" aria-selected={tab === "console"} onclick={() => (tab = "console")} data-testid="response-tab-console">
        Console{#if outcome.logs.length}<span class="count">{outcome.logs.length}</span>{/if}
      </button>
      <button role="tab" aria-selected={tab === "sent"} onclick={() => (tab = "sent")} data-testid="response-tab-sent">Enviada</button>
      <span class="spacer"></span>
      {#if tab === "body" && response?.body}
        <button onclick={copyBody} data-testid="response-copy">{copied ? "Copiado" : "Copiar"}</button>
      {/if}
    </div>

    <div class="content">
      {#if tab === "body"}
        {#if response?.body}
          {#key shownBody}
            <div class="body-wrap" data-sensitive>
              <CodeEditor value={shownBody} language={isJson ? "json" : "text"} readonly testid="response-body" />
            </div>
          {/key}
        {:else}
          <p class="empty">{response ? "Resposta sem corpo." : "—"}</p>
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
            {#each outcome.tests as t, i (i)}
              <li class:fail={!t.passed} data-testid="test-result-{i}">
                <span class="mark"><Icon name={t.passed ? "check" : "x"} size={15} /></span>
                <span class="tname">{t.name}</span>
                {#if t.error && !t.passed}<span class="terr mono">{t.error}</span>{/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="empty">Nenhum teste. Use <code>expect(res.status).toBe(200)</code> no pós-script.</p>
        {/if}
      {:else if tab === "console"}
        {#if outcome.logs.length}
          <pre class="mono logs" data-testid="response-logs">{outcome.logs.join("\n")}</pre>
        {:else}
          <p class="empty">Nada no console. Use <code>console.log()</code> nos scripts.</p>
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
        <p class="empty">A requisição não chegou a sair.</p>
      {/if}
    </div>
  {/if}
</section>

<style>
  .response {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
    background: var(--surface);
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
  }

  .status {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .stat {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    font-size: 13px;
  }

  .tests-badge {
    font-size: 12px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 10px;
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 14%, transparent);
  }

  .tests-badge.fail {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 14%, transparent);
  }

  .spacer {
    flex: 1;
  }

  .link {
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 13px;
    padding: 0;
  }

  .error {
    margin: 10px 12px 0;
    padding: 8px 10px;
    border: 1px solid var(--danger);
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
  }

  .body-wrap {
    flex: 1;
    display: flex;
    min-height: 0;
    padding: 8px;
  }

  .kv {
    border-collapse: collapse;
    width: 100%;
    user-select: text;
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
    color: var(--muted);
    width: 32%;
  }

  .tests {
    list-style: none;
    margin: 0;
    padding: 8px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .tests li {
    display: grid;
    grid-template-columns: 18px 1fr;
    gap: 2px 6px;
  }

  .mark {
    color: var(--ok);
    font-weight: 700;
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

  code,
  kbd {
    font-family: var(--mono);
    font-size: 12px;
    padding: 1px 5px;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--surface-2);
  }
</style>
