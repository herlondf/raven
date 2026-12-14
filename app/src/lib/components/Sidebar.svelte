<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import TreeItem, { drag } from "./TreeItem.svelte";
  import { store, type View, type MenuItem } from "$lib/store.svelte";
  import { newWorkspace } from "$lib/workspace-actions";
  import { api, pickFolder, pickImport } from "$lib/api";
  import { filterTree, countRequests } from "$lib/match";
  import { t, tn } from "$lib/i18n.svelte";
  import { ui } from "$lib/ui.svelte";
  import { shortcut } from "$lib/keymap";
  import { settingsWin } from "$lib/settings-window.svelte";

  // As telas ficam no alto da lateral, como as do Spider ("Local Changes (2)", "All Commits"…).
  const VIEWS: [View, string, string][] = [
    ["requests", "requests", "Requisições"],
    ["environments", "environments", "Ambientes"],
    ["runner", "runner", "Runner"],
    ["mock", "mock", "Mock server"],
    ["webhook", "webhook", "Webhooks"],
    ["monitors", "monitors", "Monitors"],
    ["history", "history", "Histórico"],
  ];

  function count(view: View): number | null {
    if (view === "requests") return total;
    if (view === "environments") return store.environments.length;
    if (view === "monitors") return store.monitors.length;
    return null;
  }

  function live(view: View): boolean {
    if (view === "mock") return !!store.mock?.running;
    if (view === "webhook") return !!store.webhook?.running;
    if (view === "monitors") return store.monitors.some((m) => m.running);
    return false;
  }

  function isActive(view: View): boolean {
    return store.view === view || (view === "requests" && (store.view === "folder" || store.view === "docs"));
  }

  // Divisória à direita: arrastar muda a largura (180–480, fica salva).
  function startResize(e: PointerEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startW = ui.side;
    const move = (ev: PointerEvent) => ui.setSide(startW + (ev.clientX - startX) / ui.zoom);
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.style.cursor = "";
    };
    document.body.style.cursor = "col-resize";
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function resizeKey(e: KeyboardEvent) {
    if (e.key === "ArrowLeft") ui.setSide(ui.side - 16);
    else if (e.key === "ArrowRight") ui.setSide(ui.side + 16);
    else return;
    e.preventDefault();
  }

  const tree = $derived(filterTree(store.tree, store.treeFilter));
  const total = $derived(store.tree.reduce((a, n) => a + countRequests(n), 0));
  let rootOver = $state(false);

  /** Os workspaces da pasta do Raven, para trocar com um clique (como no Postman). */
  async function switchMenu(e: MouseEvent) {
    const target = e.currentTarget as HTMLElement;
    const home = await api.ravenHome().catch(() => null);
    const here = store.workspace?.root;
    const items: MenuItem[] = (home?.workspaces ?? []).map((w) => ({
      label: w.name,
      icon: w.path === here ? "check" : "folder",
      disabled: w.path === here,
      run: () => store.openWorkspace(w.path),
    }));
    items.push(
      { label: t("Novo workspace…"), icon: "folder-plus", separator: items.length > 0, run: () => newWorkspace() },
      { label: t("Todos os workspaces"), icon: "switch", run: () => api.closeWorkspace() },
    );
    store.openMenu({ currentTarget: target, clientX: 0, clientY: 0, preventDefault() {}, stopPropagation() {} } as unknown as MouseEvent, items);
  }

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

  function endDrag() {
    rootOver = false;
    drag.path = drag.over = null;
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

<!-- Fim de arrasto em qualquer lugar (soltou num item, fora da janela, Esc, ou o item
     sumiu porque a árvore foi redesenhada): limpa os destaques. O pointermove sem botão
     é a rede de segurança para quando o WebView não manda dragend. -->
<svelte:window
  ondragend={endDrag}
  ondrop={endDrag}
  onpointermove={(e) => {
    if (drag.path !== null && e.buttons === 0) endDrag();
  }}
/>

<aside class="sidebar">
  <nav class="views" aria-label={t("Seções")}>
    {#each VIEWS as [view, icon, label], i (view)}
      {@const n = count(view)}
      <button
        class="view-row"
        class:active={isActive(view)}
        aria-current={isActive(view) ? "page" : undefined}
        onclick={() => (store.view = view)}
        title="{t(label)} ({shortcut(`view-${view}`) || `Ctrl+${i + 1}`})"
        data-testid="nav-{view}"
      >
        <Icon name={icon} size={15} />
        <span class="v-label">{t(label)}{#if n !== null}<span class="v-count">{" "}({n})</span>{/if}</span>
        {#if live(view)}<span class="live" title={t("Ligado")}></span>{/if}
      </button>
    {/each}
  </nav>

  <div class="ws">
    <span class="avatar" aria-hidden="true">{(store.workspace?.name ?? "?").slice(0, 1).toUpperCase()}</span>
    <div class="ws-text">
      <span class="ws-name" data-testid="workspace-name">{store.workspace?.name}</span>
      <span class="ws-path" data-sensitive title={store.workspace?.root}>{shortPath(store.workspace?.root ?? "")}</span>
    </div>
    <button class="icon" title={t("Trocar de workspace")} onclick={switchMenu} data-testid="workspace-close"><Icon name="switch" size={16} /></button>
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
    <span>{t("Collections")}</span>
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
    class:root-over={rootOver && drag.path !== null}
    aria-label="Collections"
    data-testid="tree"
    ondragover={(e) => {
      if (drag.path?.includes("/")) {
        e.preventDefault();
        rootOver = drag.over === null;
      }
    }}
    ondragleave={(e) => {
      // Sair para um filho não é sair da árvore.
      const to = e.relatedTarget as Node | null;
      if (!to || !(e.currentTarget as HTMLElement).contains(to)) rootOver = false;
    }}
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
        <button class="btn ghost" onclick={() => settingsWin.show("import")}><Icon name="import" size={15} />{t("Importar do Postman")}</button>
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

  <!-- Separador focável (setas mudam a largura): é um widget, apesar do aviso. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="resize"
    role="separator"
    aria-orientation="vertical"
    aria-label={t("Largura da lateral")}
    aria-valuenow={ui.side}
    aria-valuemin={180}
    aria-valuemax={480}
    tabindex="0"
    onpointerdown={startResize}
    ondblclick={() => ui.setSide(230)}
    onkeydown={resizeKey}
  ></div>
</aside>

<style>
  .sidebar {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    background: var(--bg);
    border-right: 1px solid var(--border);
  }

  .views {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 6px 0;
    border-bottom: 1px solid var(--border);
  }

  .view-row {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--row-h);
    margin: 0 6px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
  }

  .view-row :global(svg) {
    flex: none;
    color: var(--muted);
  }

  .view-row:hover {
    background: var(--btn);
  }

  .view-row.active {
    background: var(--selection-bg);
    color: var(--selection-fg);
  }

  .view-row.active :global(svg) {
    color: inherit;
  }

  .v-label {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .v-count {
    color: var(--muted);
  }

  .view-row.active .v-count {
    color: inherit;
    opacity: 0.8;
  }

  .live {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
  }

  .resize {
    position: absolute;
    right: -3px;
    top: 0;
    bottom: 0;
    width: 6px;
    cursor: col-resize;
    z-index: 3;
  }

  .resize:hover,
  .resize:focus-visible {
    outline: none;
    background: color-mix(in srgb, var(--accent) 40%, transparent);
  }

  .ws {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 8px 8px 12px;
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
    border: 1px solid var(--btn-border, transparent);
    border-radius: var(--radius);
    background: var(--btn);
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
    padding: 6px 8px 4px 14px;
    border-top: 1px solid var(--border);
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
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
    height: var(--control-h);
    border: 1px solid var(--field-border, transparent);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--faint);
  }

  .filter:hover {
    border-color: var(--border-strong);
  }

  .filter:focus-within {
    border-color: var(--accent);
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
