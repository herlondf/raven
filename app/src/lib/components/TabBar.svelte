<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { store, isDirty, type Tab } from "$lib/store.svelte";
  import { methodColor } from "$lib/format";

  let dragging = $state<string | null>(null);
  let over = $state<string | null>(null);

  function menu(e: MouseEvent, t: Tab) {
    const others = store.tabs.filter((x) => x.id !== t.id).map((x) => x.id);
    const i = store.tabs.findIndex((x) => x.id === t.id);
    store.openMenu(e, [
      { label: "Fechar", icon: "x", shortcut: "Ctrl+W", run: () => store.closeTab(t.id) },
      { label: "Fechar as outras", disabled: !others.length, run: () => store.closeTabs(others) },
      { label: "Fechar as da direita", disabled: i === store.tabs.length - 1, run: () => store.closeTabs(store.tabs.slice(i + 1).map((x) => x.id)) },
      { label: "Fechar as salvas", run: () => store.closeTabs(store.tabs.filter((x) => !isDirty(x)).map((x) => x.id)) },
      { label: "Manter aberta", icon: "check", disabled: !t.preview, separator: true, run: () => store.pin(t) },
      { label: "Mostrar na árvore", icon: "folder-open", disabled: !t.path, run: () => revealInTree(t.path!) },
      { label: "Copiar caminho", icon: "copy", disabled: !t.path, run: () => navigator.clipboard.writeText(t.path!) },
      { label: "Reabrir aba fechada", icon: "undo", shortcut: "Ctrl+Shift+T", separator: true, run: () => store.reopenClosed() },
    ]);
  }

  function revealInTree(path: string) {
    store.treeFilter = "";
    store.view = "requests";
    requestAnimationFrame(() => {
      const el = document.querySelector<HTMLElement>(`[data-testid="tree-request-${CSS.escape(path)}"]`);
      el?.scrollIntoView({ block: "center" });
      el?.focus();
    });
  }
</script>

<div class="tabbar" role="tablist" data-testid="tabbar">
  {#each store.tabs as t (t.id)}
    <div
      class="tab"
      class:active={t.id === store.activeTabId}
      class:preview={t.preview && !isDirty(t)}
      class:over={over === t.id && dragging !== t.id}
      role="presentation"
      draggable="true"
      ondragstart={(e) => {
        dragging = t.id;
        e.dataTransfer?.setData("text/plain", t.id);
      }}
      ondragover={(e) => {
        if (!dragging) return;
        e.preventDefault();
        over = t.id;
      }}
      ondrop={(e) => {
        e.preventDefault();
        if (dragging) store.moveTab(dragging, t.id);
        dragging = over = null;
      }}
      ondragend={() => (dragging = over = null)}
    >
      <button
        role="tab"
        aria-selected={t.id === store.activeTabId}
        class="label"
        onclick={() => (store.activeTabId = t.id)}
        ondblclick={() => store.pin(t)}
        onauxclick={(e) => e.button === 1 && store.closeTab(t.id)}
        oncontextmenu={(e) => menu(e, t)}
        title={t.path ?? "não salva"}
        data-testid="tab-{t.path ?? t.id}"
      >
        <span class="method" style:color={methodColor(t.method)}>{t.method === "DELETE" ? "DEL" : t.method}</span>
        <span class="name">{t.name || "sem nome"}</span>
        {#if t.fromAi}<span class="ai" title="Aberta pela IA">IA</span>{/if}
      </button>
      <button class="close" class:dirty={isDirty(t)} aria-label="Fechar aba" title="Fechar (Ctrl+W)" onclick={() => store.closeTab(t.id)} data-testid="tab-close-{t.path ?? t.id}">
        <span class="dot" title="Alterações não salvas"></span>
        <span class="x"><Icon name="x" size={13} /></span>
      </button>
    </div>
  {/each}
  <button class="new" title="Nova requisição avulsa (Ctrl+T)" onclick={() => store.newScratch()} data-testid="tab-new"><Icon name="plus" size={16} /></button>
</div>

<style>
  .tabbar {
    display: flex;
    align-items: stretch;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    min-height: 38px;
    scrollbar-width: none;
  }

  .tabbar::-webkit-scrollbar {
    display: none;
  }

  .tab {
    position: relative;
    display: flex;
    align-items: center;
    max-width: 220px;
    border-right: 1px solid var(--border);
    color: var(--muted);
  }

  .tab:hover {
    color: var(--text);
    background: color-mix(in srgb, var(--surface) 50%, transparent);
  }

  .tab.active {
    background: var(--surface);
    color: var(--text);
  }

  .tab.active::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 2px;
    background: var(--accent);
  }

  .tab.active::before {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 1px;
    background: var(--surface);
  }

  .tab.over {
    box-shadow: inset 2px 0 0 var(--accent);
  }

  .tab.preview .name {
    font-style: italic;
  }

  .label {
    display: flex;
    align-items: center;
    gap: 7px;
    border: 0;
    background: none;
    padding: 0 2px 0 12px;
    min-width: 0;
    height: 100%;
    color: inherit;
  }

  .method {
    font-family: var(--mono);
    font-size: 9.5px;
    font-weight: 700;
  }

  .name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 12.5px;
  }

  .ai {
    font-size: 9.5px;
    font-weight: 700;
    color: var(--accent-text);
    background: var(--accent);
    border-radius: 4px;
    padding: 0 4px;
  }

  .close {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    margin: 0 6px 0 2px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--muted);
  }

  .close > * {
    grid-area: 1 / 1;
  }

  .close .x {
    display: inline-flex;
    visibility: hidden;
  }

  .tab:hover .close .x,
  .tab.active .close .x {
    visibility: visible;
  }

  .close .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    visibility: hidden;
  }

  .close.dirty .dot {
    visibility: visible;
  }

  .tab:hover .close.dirty .dot {
    visibility: hidden;
  }

  .close.dirty .x {
    visibility: hidden;
  }

  .tab:hover .close.dirty .x {
    visibility: visible;
  }

  .close:hover {
    color: var(--text);
    background: var(--surface-3);
  }

  .new {
    display: inline-flex;
    align-items: center;
    border: 0;
    background: none;
    color: var(--muted);
    padding: 0 12px;
  }

  .new:hover {
    color: var(--text);
  }
</style>
