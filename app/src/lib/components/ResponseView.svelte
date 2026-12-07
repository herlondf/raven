<script lang="ts">
  import type { Response } from "$lib/types";
  import { formatSize, formatTime, prettyJson } from "$lib/format";

  let {
    response,
    error,
    sending,
  }: { response: Response | null; error: string | null; sending: boolean } = $props();

  let tab = $state<"body" | "headers">("body");
  let copied = $state(false);

  const contentType = $derived(
    response?.headers.find((h) => h.name.toLowerCase() === "content-type")?.value ?? "",
  );
  const shownBody = $derived(
    response ? (contentType.includes("json") ? prettyJson(response.body) : response.body) : "",
  );
  const statusClass = $derived.by(() => {
    const s = response?.status ?? 0;
    if (s >= 500) return "server-error";
    if (s >= 400) return "client-error";
    if (s >= 300) return "redirect";
    return "ok";
  });

  async function copyBody() {
    await navigator.clipboard.writeText(shownBody);
    copied = true;
    setTimeout(() => (copied = false), 1200);
  }
</script>

<section class="response" data-testid="response-panel" aria-busy={sending}>
  {#if error}
    <div class="error" role="alert" data-testid="response-error">
      <strong>Não foi possível enviar</strong>
      <p class="mono">{error}</p>
    </div>
  {:else if response}
    <header class="meta">
      <span class="status {statusClass}" data-testid="response-status">
        {response.status}
        {response.status_text}
      </span>
      <span class="stat" data-testid="response-time">{formatTime(response.elapsed_ms)}</span>
      <span class="stat" data-testid="response-size">{formatSize(response.size)}</span>
      {#if sending}<span class="stat">enviando…</span>{/if}
    </header>
    <div class="tabs" role="tablist">
      <button
        role="tab"
        aria-selected={tab === "body"}
        onclick={() => (tab = "body")}
        data-testid="response-tab-body">Corpo</button
      >
      <button
        role="tab"
        aria-selected={tab === "headers"}
        onclick={() => (tab = "headers")}
        data-testid="response-tab-headers"
        >Headers<span class="count">{response.headers.length}</span></button
      >
      <span class="spacer"></span>
      {#if tab === "body" && response.body}
        <button onclick={copyBody} data-testid="response-copy">{copied ? "Copiado" : "Copiar"}</button>
      {/if}
    </div>
    <div class="content">
      {#if tab === "body"}
        {#if response.body}
          <pre class="mono body" data-testid="response-body">{shownBody}</pre>
        {:else}
          <p class="empty">Resposta sem corpo.</p>
        {/if}
      {:else}
        <table class="mono headers" data-testid="response-headers">
          <tbody>
            {#each response.headers as h, i (i)}
              <tr><th>{h.name}</th><td>{h.value}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </div>
  {:else if sending}
    <p class="empty">Enviando…</p>
  {:else}
    <p class="empty">
      A resposta aparece aqui. <kbd>Ctrl</kbd> + <kbd>Enter</kbd> envia.
    </p>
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
    gap: 16px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border);
  }

  .status {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .status.ok { color: var(--ok); }
  .status.redirect { color: var(--redirect); }
  .status.client-error { color: var(--client-error); }
  .status.server-error { color: var(--server-error); }

  .stat {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .spacer {
    flex: 1;
  }

  .content {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .body {
    margin: 0;
    padding: 12px;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }

  .headers {
    border-collapse: collapse;
    width: 100%;
    user-select: text;
  }

  .headers th,
  .headers td {
    text-align: left;
    vertical-align: top;
    padding: 6px 12px;
    border-bottom: 1px solid var(--border);
    word-break: break-all;
  }

  .headers th {
    font-weight: 500;
    color: var(--muted);
    width: 30%;
  }

  .error {
    margin: 12px;
    padding: 12px;
    border: 1px solid var(--danger);
    border-radius: var(--radius);
    color: var(--danger);
  }

  .error p {
    margin: 6px 0 0;
    color: var(--text);
    word-break: break-word;
  }

  kbd {
    font-family: var(--mono);
    font-size: 12px;
    padding: 1px 5px;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--surface-2);
  }
</style>
