<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import TreeItem, { drag } from "./TreeItem.svelte";
  import { store } from "$lib/store.svelte";
  import { api, pickFolder, pickImport } from "$lib/api";
  import { filterTree, countRequests } from "$lib/match";
  import { t, tn } from "$lib/i18n.svelte";

  const tree = $derived(filterTree(store.tree, store.treeFilter));
  const total = $derived(store.tree.reduce((a, n) => a + countRequests(n), 0));
  let filterEl = $state<HTMLInputElement | null>(null);
  let rootOver = $state(false);

  function wsMenu(e: MouseEvent) {
    store.openMenu(e, [
      { label: t("Trocar de workspace"), icon: "switch", run: () => api.closeWorkspace() },
      { label: t("Nova requisição"), icon: "file-plus", separator: true, run: () => store.createRequestIn("") },
      { label: t("Nova pasta"), icon: "folder-plus", run: () => store.newFolderIn("") },
      { label: t("Rodar todos os testes"), icon: "play", run: () => store.runTarget("") },
      { label: t("Importar…"), icon: "import", separator: true, run: () => pickImport(t("Importar: Postman, OpenAPI, Insomnia ou HAR")).then((f) => { if (f) store.importInto(f); }) },
      { label: t("Importar pasta do Bruno…"), icon: "folder-open", run: () => pickFolder(t("Pasta da collection do Bruno (com bruno.json)")).then((f) => { if (f) store.importInto(f); }) },
      { label: t("Exportar OpenAPI…"), icon: "export", run: () => store.exportOpenapi("") },
      { label: t("Documentação"), icon: "book", run: () => store.showDocs("") },
      { label: t("Copiar caminho do workspace"), icon: "copy", separator: true, run: () => navigator.clipboard.writeText(store.workspace?.root ?? "") },
    ]);
  }

  function onRootDrop(e: DragEvent) {
    e.preventDefault();
    rootOver = false;
    const from = drag.path;
    drag.path = drag.over = null;
    if (from && from.includes("/")) store.moveItem(from, "");
  }

  /** "/home/ana/projetos/loja/api" → "~/…/loja/api": o fim do caminho é o que identifica. */
  function shortPath(p: string): string {
    const home = p.match(/^\/(?:home|Users)\/[^/]+/)?.[0] ?? p.match(/^[A-Za-z]:\\Users\\[^\\]+/)?.[0];
    let rest = home ? "~" + p.slice(home.length) : p;
    const sep = rest.includes("\\") && !rest.includes("/") ? "\\" : "/";
    const parts = rest.split(sep).filter(Boolean);
    if (parts.length > 3) rest = [parts[0] === "~" || parts[0].endsWith(":") ? parts[0] : "", "…", ...parts.slice(-2)].join(sep);
    return rest;
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "f" && store.workspace) {
      e.preventDefault();
      store.view = "requests";
      filterEl?.focus();
    }
  }}
/>

<aside class="sidebar">
  <div class="ws">
    <span class="avatar" aria-hidden="true">{(store.workspace?.name ?? "?").slice(0, 1).toUpperCase()}</span>
    <div class="ws-text">
      <span class="ws-name" data-testid="workspace-name">{store.workspace?.name}</span>
      <span class="ws-path" data-sensitive title={store.workspace?.root}>{shortPath(store.workspace?.root ?? "")}</span>
    </div>
    <button class="icon" title={t("Trocar de workspace")} onclick={() => api.closeWorkspace()} data-testid="workspace-close"><Icon name="switch" size={16} /></button>
    <button class="icon" title={t("Mais ações")} onclick={wsMenu} data-testid="workspace-menu"><Icon name="more" size={16} /></button>
  </div>

  <div class="env">
    <span class="env-icon"><Icon name="globe" size={15} /></span>
    <select
      value={store.activeEnv ?? ""}
      onchange={(e) => store.setEnvironment((e.currentTarget as HTMLSelectElement).value || null)}
      data-testid="env-select"
      aria-label={t("Ambiente ativo")}
    >
      <option value="">{t("Sem ambiente")}</option>
      {#each store.environments as env (env)}
        <option value={env}>{env}</option>
      {/each}
    </select>
    <button
      class="icon"
      title={t("Editar ambientes (Ctrl+2)")}
      onclick={() => {
        store.envSelected = store.activeEnv ?? store.environments[0] ?? null;
        store.view = "environments";
      }}
      data-testid="env-edit"><Icon name="pencil" size={15} /></button
    >
  </div>

  <div class="head">
    <span>Collections <span class="total">{total}</span></span>
    <div class="actions">
      <button class="icon" title={t("Nova requisição")} onclick={() => store.createRequestIn("")} data-testid="tree-new-request"><Icon name="file-plus" size={16} /></button>
      <button class="icon" title={t("Nova pasta")} onclick={() => store.newFolderIn("")} data-testid="tree-new-folder"><Icon name="folder-plus" size={16} /></button>
      <button class="icon" title={t("Rodar todos os testes")} onclick={() => store.runTarget("")} data-testid="tree-run-all"><Icon name="play" size={15} /></button>
    </div>
  </div>

  {#if store.tree.length}
    <label class="filter">
      <Icon name="search" size={14} />
      <input
        bind:this={filterEl}
        bind:value={store.treeFilter}
        placeholder={t("Filtrar")}
        spellcheck="false"
        onkeydown={(e) => {
          if (e.key === "Escape") store.treeFilter = "";
          if (e.key === "ArrowDown") {
            e.preventDefault();
            document.querySelector<HTMLElement>("[data-tree-row]")?.focus();
          }
        }}
        data-testid="tree-filter"
      />
      {#if store.treeFilter}
        <button class="clear" onclick={() => (store.treeFilter = "")} aria-label={t("Limpar filtro")}><Icon name="x" size={12} /></button>
      {:else}
        <kbd>Ctrl ⇧ F</kbd>
      {/if}
    </label>
  {/if}

  <nav
    class="tree"
    class:root-over={rootOver}
    aria-label="Collections"
    data-testid="tree"
    ondragover={(e) => {
      if (drag.path?.includes("/")) {
        e.preventDefault();
        rootOver = drag.over === null;
      }
    }}
    ondragleave={() => (rootOver = false)}
    ondrop={onRootDrop}
  >
    {#if tree.length}
      <ul role="tree">
        {#each tree as node (node.path)}
          <TreeItem {node} />
        {/each}
      </ul>
    {:else if store.treeFilter}
      <p class="empty">{t("Nada com \"{filtro}\".", { filtro: store.treeFilter })}</p>
    {:else}
      <div class="empty-state">
        <Icon name="feather" size={28} />
        <p>{t("Nenhuma requisição ainda.")}</p>
        <button class="btn primary" onclick={() => store.createRequestIn("")}><Icon name="file-plus" size={15} />{t("Nova requisição")}</button>
        <button class="btn ghost" onclick={() => (store.view = "settings")}><Icon name="import" size={15} />{t("Importar do Postman")}</button>
      </div>
    {/if}
  </nav>

  {#if store.git?.available}
    {@const g = store.git}
    <div class="gitbar" data-testid="git-bar">
      {#if g.repo}
        <button class="gitbtn" onclick={() => (store.gitOpen = true)} title={t("Mudanças e commit")}>
          <Icon name="git" size={14} />
          <span class="mono b">{g.branch ?? t("sem branch")}</span>
          {#if g.ahead}<span class="muted">↑{g.ahead}</span>{/if}
          {#if g.behind}<span class="muted">↓{g.behind}</span>{/if}
          <span class="spacer"></span>
          {#if g.files.length}
            <span class="changes" data-testid="git-changes">{tn(g.files.length, "{n} mudança", "{n} mudanças")}</span>
          {:else}
            <span class="muted"><Icon name="check" size={12} /></span>
          {/if}
        </button>
      {:else}
        <button class="gitbtn" onclick={() => api.gitInit().catch((e) => store.toast("error", String(e)))} title={t("git init na pasta do workspace")}>
          <Icon name="git" size={14} /><span class="muted">{t("Sem git")}</span><span class="spacer"></span><span class="link">{t("Iniciar")}</span>
        </button>
      {/if}
    </div>
  {/if}
</aside>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg);
    border-right: 1px solid var(--border);
  }

  .ws {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 8px 10px 12px;
  }

  .avatar {
    flex: none;
    width: 30px;
    height: 30px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: var(--accent-soft);
    color: var(--accent-fg);
    font-weight: 600;
  }

  .ws-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    line-height: 1.25;
  }

  .ws-name {
    font-weight: 600;
    font-size: 14px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ws-path {
    font-size: 11px;
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .env {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 0 8px 10px 12px;
  }

  .env select {
    flex: 1;
    min-width: 0;
    height: var(--control-h);
    padding: 0 8px 0 30px;
    margin-left: -26px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-weight: 600;
  }

  .env select:hover {
    border-color: var(--border-strong);
  }

  .env-icon {
    position: relative;
    z-index: 1;
    left: 9px;
    display: inline-flex;
    color: var(--accent-fg);
    pointer-events: none;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 8px 4px 14px;
    border-top: 1px solid var(--border);
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .total {
    margin-left: 4px;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--faint);
    font-size: 10.5px;
  }

  .actions {
    display: flex;
    gap: 0;
  }

  .filter {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 8px 6px 12px;
    padding: 0 8px;
    height: 28px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--faint);
  }

  .filter:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .filter input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    outline: none;
    color: var(--text);
    font-size: 12.5px;
  }

  .filter kbd {
    font-size: 9.5px;
    border-bottom-width: 1px;
  }

  .clear {
    display: inline-flex;
    border: 0;
    background: none;
    color: var(--muted);
    padding: 2px;
  }

  .tree {
    flex: 1;
    overflow: auto;
    padding-bottom: 12px;
    border-radius: var(--radius);
  }

  .gitbar {
    border-top: 1px solid var(--border);
    padding: 6px 8px;
  }

  .gitbtn {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 6px;
    font: inherit;
    font-size: 12px;
    color: var(--muted);
    background: none;
    border: 0;
    border-radius: var(--radius);
    cursor: pointer;
  }

  .gitbtn:hover {
    background: var(--surface);
    color: var(--text);
  }

  .gitbtn .b {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 120px;
  }

  .gitbtn .changes {
    color: var(--warn);
    font-weight: 600;
  }

  .gitbtn .link {
    color: var(--accent);
  }

  .tree.root-over {
    box-shadow: inset 0 0 0 1px var(--accent);
    background: var(--accent-soft);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .empty {
    padding: 12px 16px;
    font-size: 13px;
    color: var(--muted);
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 28px 16px;
    text-align: center;
    color: var(--faint);
  }

  .empty-state p {
    margin: 0 0 4px;
    color: var(--muted);
  }

  .empty-state .btn {
    width: 100%;
  }
</style>
