<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { formatDateTime, formatTime, methodColor, statusClass } from "$lib/format";
  import type { HistoryEntry } from "$lib/types";

  let items = $state<HistoryEntry[]>([]);
  let filter = $state("");

  const shown = $derived(
    filter
      ? items.filter((i) => `${i.method} ${i.url} ${i.name}`.toLowerCase().includes(filter.toLowerCase()))
      : items,
  );

  $effect(() => {
    void store.historyVersion;
    api.history(300).then((h) => (items = h), () => {});
  });

  async function reopen(h: HistoryEntry) {
    const outcome = await store.attempt(() => api.historyItem(h.id));
    if (!outcome) return;
    if (h.path) {
      const tab = await store.openRequest(h.path);
      if (tab) tab.outcome = outcome;
    } else {
      const tab = store.newScratch();
      tab.name = h.name || "Do histórico";
      tab.method = h.method;
      tab.url = h.url;
      tab.outcome = outcome;
    }
  }

  async function clear() {
    if (!(await store.confirm("Apagar o histórico deste workspace?", "Apagar"))) return;
    await store.attempt(() => api.clearHistory());
    items = [];
  }
</script>

<div class="view" data-testid="history-view">
  <header class="view-head">
    <h2>Histórico</h2>
    <input class="field filter" placeholder="Filtrar" bind:value={filter} data-testid="history-filter" />
    <span class="spacer"></span>
    {#if items.length}<button class="btn danger-text" onclick={clear} data-testid="history-clear">Limpar</button>{/if}
  </header>
  <div class="body">
    {#if shown.length}
      <table class="tbl" data-testid="history-list">
        <tbody>
          {#each shown as h (h.id)}
            <tr class="clickable" onclick={() => reopen(h)} data-testid="history-item-{h.id}">
              <td class="muted nowrap">{formatDateTime(h.ts)}</td>
              <td class="method" style:color={methodColor(h.method)}>{h.method}</td>
              <td class="mono url" data-sensitive>{h.url}</td>
              <td class="status {statusClass(h.status)}">{h.status ?? "erro"}</td>
              <td class="muted nowrap">{h.elapsed_ms != null ? formatTime(h.elapsed_ms) : ""}</td>
              <td class="danger-text">{#if !h.passed}<Icon name="x" size={14} />{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="empty">Nada enviado ainda neste workspace.</p>
    {/if}
  </div>
</div>

<style>
  .body {
    overflow: auto;
    padding: 0 16px 24px;
  }

  .filter {
    width: 260px;
  }

  .clickable {
    cursor: pointer;
  }

  .clickable:hover {
    background: var(--surface-2);
  }

  .url {
    word-break: break-all;
  }

  .nowrap {
    white-space: nowrap;
  }
</style>
