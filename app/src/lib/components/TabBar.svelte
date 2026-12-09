<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import Spinner from "$lib/components/Spinner.svelte";
  import { tip } from "$lib/tooltip";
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
        use:tip={tab.path ?? t("não salva")}
        data-testid="tab-{tab.path ?? tab.id}"
      >
        {#if tab.sending}
          <Spinner size={12} label={t("Enviando…")} />
        {:else}
          <span class="method" style:color={methodColor(tab.method)}>{tab.method === "DELETE" ? "DEL" : tab.method}</span>
        {/if}
        <span class="name">{tab.name || t("sem nome")}</span>
        {#if tab.fromAi}<span class="ai" use:tip={t("Aberta pela IA")}>{t("IA")}</span>{/if}
      </button>
      <button class="close" class:dirty={isDirty(tab)} aria-label={t("Fechar aba")} use:tip={{ text: isDirty(tab) ? t("Fechar (há alterações não salvas)") : t("Fechar aba"), shortcut: "Ctrl+W" }} onclick={() => store.closeTab(tab.id)} data-testid="tab-close-{tab.path ?? tab.id}">
        <span class="dot"></span>
        <span class="x"><Icon name="x" size={12} /></span>
      </button>
    </div>
  {/each}
  <button class="new" aria-label={t("Nova requisição avulsa")} use:tip={{ text: t("Nova requisição avulsa"), shortcut: "Ctrl+T" }} onclick={() => store.newScratch()} data-testid="tab-new"><Icon name="plus" size={16} /></button>
</div>

<style>
  /* Faixa de abas no molde do Spider: fundo da moldura (--rail), aba ativa com
     o fundo do painel, contorno de 1 px e cantos de cima arredondados, sem barra de destaque. */
  .tabbar {
    display: flex;
    align-items: stretch;
    gap: 1px;
    padding: 0 4px;
    background: var(--rail);
    /* Linha de baixo como sombra interna: a aba ativa pinta por cima e "abre" para o painel. */
    box-shadow: inset 0 -1px 0 var(--border);
    overflow-x: auto;
    min-height: 32px;
    scrollbar-width: none;
  }

  :global(:root[data-density="compact"]) .tabbar {
    min-height: 28px;
  }

  .tabbar::-webkit-scrollbar {
    display: none;
  }

  .tab {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    min-width: 90px;
    max-width: 220px;
    margin: 3px 0 0;
    border: 1px solid transparent;
    border-bottom: none;
    border-radius: 7px 7px 0 0;
    color: var(--muted);
  }

  .tab:hover:not(.active) {
    color: var(--text);
  }

  /* Hover: um degrau entre a moldura e o painel, recuado 2×3 com raio 6. */
  .tab:hover:not(.active)::before {
    content: "";
    position: absolute;
    inset: 0 2px 3px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--rail) 40%, var(--surface));
    z-index: -1;
  }

  .tab.active {
    background: var(--surface);
    border-color: var(--border);
    color: var(--text);
  }

  .tab.over {
    box-shadow: inset 2px 0 0 var(--accent);
  }

  .tab.preview .name {
    font-style: italic;
  }

  .label {
    position: relative;
    display: flex;
    align-items: center;
    gap: 7px;
    flex: 1;
    border: 0;
    background: none;
    padding: 0 2px 0 10px;
    min-width: 0;
    height: 100%;
    color: inherit;
  }

  .method {
    font-family: var(--mono);
    font-size: 9.5px;
    font-weight: 600;
  }

  .name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 13px;
  }

  .tab.active .name {
    font-weight: 600;
  }

  .ai {
    font-size: 9.5px;
    font-weight: 600;
    color: var(--accent-text);
    background: var(--accent);
    border-radius: 4px;
    padding: 0 4px;
  }

  .close {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    margin: 0 5px 0 2px;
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

  /* Alterações não salvas: ponto na cor de aviso, no lugar do ×. */
  .close .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--warn);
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
    background: var(--btn-hover);
  }

  .new {
    flex: none;
    align-self: center;
    display: inline-grid;
    place-items: center;
    width: 26px;
    height: 26px;
    margin-left: 2px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--muted);
  }

  .new:hover {
    color: var(--text);
    background: var(--btn);
  }
</style>
