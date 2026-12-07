<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { store, isDirty } from "$lib/store.svelte";
  import { methodColor } from "$lib/format";
</script>

<div class="tabbar" role="tablist" data-testid="tabbar">
  {#each store.tabs as t (t.id)}
    <div class="tab" class:active={t.id === store.activeTabId} role="presentation">
      <button
        role="tab"
        aria-selected={t.id === store.activeTabId}
        class="label"
        onclick={() => (store.activeTabId = t.id)}
        onauxclick={(e) => e.button === 1 && store.closeTab(t.id)}
        title={t.path ?? "não salva"}
        data-testid="tab-{t.path ?? t.id}"
      >
        <span class="method" style:color={methodColor(t.method)}>{t.method}</span>
        <span class="name">{t.name || "sem nome"}</span>
        {#if t.fromAi}<span class="ai" title="Aberta pela IA">IA</span>{/if}
        {#if isDirty(t)}<span class="dot" title="Alterações não salvas">●</span>{/if}
      </button>
      <button class="close" aria-label="Fechar aba" onclick={() => store.closeTab(t.id)} data-testid="tab-close-{t.path ?? t.id}">×</button>
    </div>
  {/each}
  <button class="new" title="Nova requisição avulsa (Ctrl+T)" onclick={() => store.newScratch()} data-testid="tab-new"><Icon name="plus" size={16} /></button>
</div>

<style>
  .tabbar {
    display: flex;
    align-items: stretch;
    gap: 1px;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    min-height: 38px;
    scrollbar-width: thin;
  }

  .tab {
    display: flex;
    align-items: center;
    max-width: 240px;
    border-right: 1px solid var(--border);
    background: var(--bg);
  }

  .tab.active {
    background: var(--surface);
    box-shadow: inset 0 -2px 0 var(--accent);
  }

  .label {
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: none;
    padding: 0 4px 0 12px;
    min-width: 0;
    height: 100%;
  }

  .method {
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 700;
  }

  .name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 13px;
  }

  .dot {
    color: var(--accent);
    font-size: 9px;
  }

  .ai {
    font-size: 10px;
    font-weight: 700;
    color: var(--accent-text);
    background: var(--accent);
    border-radius: 4px;
    padding: 0 4px;
  }

  .close {
    border: 0;
    background: none;
    color: var(--muted);
    padding: 0 8px;
    font-size: 15px;
    height: 100%;
  }

  .close:hover {
    color: var(--text);
  }

  .new {
    border: 0;
    background: none;
    color: var(--muted);
    padding: 0 12px;
  }

  .new:hover {
    color: var(--text);
  }
</style>
