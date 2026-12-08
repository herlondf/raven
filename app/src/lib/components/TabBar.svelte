<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { store, isDirty, type Tab } from "$lib/store.svelte";
  import { methodColor } from "$lib/format";
  import { t } from "$lib/i18n.svelte";

  let dragging = $state<string | null>(null);
  let over = $state<string | null>(null);

  function menu(e: MouseEvent, tab: Tab) {
    const others = store.tabs.filter((x) => x.id !== tab.id).map((x) => x.id);
    const i = store.tabs.findIndex((x) => x.id === tab.id);
    store.openMenu(e, [
      { label: t("Fechar"), icon: "x", shortcut: "Ctrl+W", run: () => store.closeTab(tab.id) },
      { label: t("Fechar as outras"), disabled: !others.length, run: () => store.closeTabs(others) },
      { label: t("Fechar as da direita"), disabled: i === store.tabs.length - 1, run: () => store.closeTabs(store.tabs.slice(i + 1).map((x) => x.id)) },
      { label: t("Fechar as salvas"), run: () => store.closeTabs(store.tabs.filter((x) => !isDirty(x)).map((x) => x.id)) },
      { label: t("Manter aberta"), icon: "check", disabled: !tab.preview, separator: true, run: () => store.pin(tab) },
      { label: t("Mostrar na árvore"), icon: "folder-open", disabled: !tab.path, run: () => revealInTree(tab.path!) },
      { label: t("Copiar caminho"), icon: "copy", disabled: !tab.path, run: () => navigator.clipboard.writeText(tab.path!) },
      { label: t("Reabrir aba fechada"), icon: "undo", shortcut: "Ctrl+Shift+T", separator: true, run: () => store.reopenClosed() },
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
  {#each store.tabs as tab (tab.id)}
    <div
      class="tab"
      class:active={tab.id === store.activeTabId}
      class:preview={tab.preview && !isDirty(tab)}
      class:over={over === tab.id && dragging !== tab.id}
      role="presentation"
      draggable="true"
      ondragstart={(e) => {
        dragging = tab.id;
        e.dataTransfer?.setData("text/plain", tab.id);
      }}
      ondragover={(e) => {
        if (!dragging) return;
        e.preventDefault();
        over = tab.id;
      }}
      ondrop={(e) => {
        e.preventDefault();
        if (dragging) store.moveTab(dragging, tab.id);
        dragging = over = null;
      }}
      ondragend={() => (dragging = over = null)}
    >
      <button
        role="tab"
        aria-selected={tab.id === store.activeTabId}
        class="label"
        onclick={() => (store.activeTabId = tab.id)}
        ondblclick={() => store.pin(tab)}
        onauxclick={(e) => e.button === 1 && store.closeTab(tab.id)}
        oncontextmenu={(e) => menu(e, tab)}
        title={tab.path ?? t("não salva")}
        data-testid="tab-{tab.path ?? tab.id}"
      >
        <span class="method" style:color={methodColor(tab.method)}>{tab.method === "DELETE" ? "DEL" : tab.method}</span>
        <span class="name">{tab.name || t("sem nome")}</span>
        {#if tab.fromAi}<span class="ai" title={t("Aberta pela IA")}>{t("IA")}</span>{/if}
      </button>
      <button class="close" class:dirty={isDirty(tab)} aria-label={t("Fechar aba")} title={t("Fechar (Ctrl+W)")} onclick={() => store.closeTab(tab.id)} data-testid="tab-close-{tab.path ?? tab.id}">
        <span class="dot" title={t("Alterações não salvas")}></span>
        <span class="x"><Icon name="x" size={13} /></span>
      </button>
    </div>
  {/each}
  <button class="new" title={t("Nova requisição avulsa (Ctrl+T)")} onclick={() => store.newScratch()} data-testid="tab-new"><Icon name="plus" size={16} /></button>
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
