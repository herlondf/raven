<script lang="ts" module>
  // Item sendo arrastado (um só por vez, compartilhado entre os itens).
  export const drag = $state<{ path: string | null; over: string | null }>({ path: null, over: null });

  /** Pasta onde algo solto sobre `path` vai parar. */
  export function dropFolder(path: string, kind: "folder" | "request"): string {
    if (kind === "folder") return path;
    const i = path.lastIndexOf("/");
    return i < 0 ? "" : path.slice(0, i);
  }

  /** Foca a linha anterior/seguinte da árvore. */
  function focusRow(from: HTMLElement, delta: number) {
    const rows = [...document.querySelectorAll<HTMLElement>("[data-tree-row]")];
    rows[rows.indexOf(from) + delta]?.focus();
  }
</script>

<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import Highlight from "$lib/components/Highlight.svelte";
  import TreeItem from "./TreeItem.svelte";
  import { store, type MenuItem } from "$lib/store.svelte";
  import { countRequests } from "$lib/match";
  import { methodColor } from "$lib/format";
  import type { TreeNode } from "$lib/types";
  import { t } from "$lib/i18n.svelte";

  let { node, depth = 0 }: { node: TreeNode; depth?: number } = $props();

  let open = $state(true);
  const filtering = $derived(store.treeFilter.trim() !== "");
  const expanded = $derived(open || filtering);
  const mark = $derived(store.gitMarks.get(node.path));
  const active = $derived(node.kind === "request" && store.activeTab?.path === node.path);
  const count = $derived(node.kind === "folder" ? countRequests(node) : 0);
  const dropHere = $derived(drag.path !== null && drag.over === node.path);

  function activate(pin: boolean) {
    if (node.kind === "folder") open = !open;
    else store.openRequest(node.path, !pin);
  }

  function menuItems(): MenuItem[] {
    const p = node.path;
    const items: MenuItem[] = [];
    if (node.kind === "folder") {
      items.push(
        { label: t("Nova requisição"), icon: "file-plus", run: () => store.createRequestIn(p) },
        { label: t("Nova pasta"), icon: "folder-plus", run: () => store.newFolderIn(p) },
        { label: t("Rodar testes da pasta"), icon: "play", separator: true, run: () => store.runTarget(p) },
        { label: t("Variáveis, headers e scripts"), icon: "settings", run: () => { store.folderPath = p; store.view = "folder"; } },
        { label: t("Exportar OpenAPI…"), icon: "export", run: () => store.exportOpenapi(p) },
        { label: t("Ver documentação"), icon: "book", run: () => store.showDocs(p) },
      );
    } else {
      items.push(
        { label: t("Abrir"), icon: "arrow-up-right", shortcut: "Enter", run: () => store.openRequest(p) },
        { label: t("Rodar testes"), icon: "play", run: () => store.runTarget(p) },
      );
    }
    items.push(
      { label: t("Renomear"), icon: "pencil", shortcut: "F2", separator: true, run: () => store.renameItem(p, node.name) },
      { label: t("Duplicar"), icon: "duplicate", shortcut: "Ctrl+D", run: () => store.duplicateItem(p) },
      { label: t("Mover para a raiz"), icon: "folder", disabled: !p.includes("/"), run: () => store.moveItem(p, "") },
      { label: t("Copiar caminho"), icon: "copy", run: () => navigator.clipboard.writeText(p) },
      { label: t("Apagar"), icon: "trash", shortcut: "Del", danger: true, separator: true, run: () => store.deleteItem(p, node.name) },
    );
    return items;
  }

  function onKey(e: KeyboardEvent) {
    const row = e.currentTarget as HTMLElement;
    if (e.key === "F2") store.renameItem(node.path, node.name);
    else if (e.key === "Delete") store.deleteItem(node.path, node.name);
    else if (e.key === "d" && (e.ctrlKey || e.metaKey)) store.duplicateItem(node.path);
    else if (e.key === "Enter") activate(true);
    else if (e.key === "ArrowDown") focusRow(row, 1);
    else if (e.key === "ArrowUp") focusRow(row, -1);
    else if (e.key === "ArrowRight" && node.kind === "folder" && !open) open = true;
    else if (e.key === "ArrowLeft" && node.kind === "folder" && open) open = false;
    else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) store.openMenu(e, menuItems());
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function onDragStart(e: DragEvent) {
    drag.path = node.path;
    e.dataTransfer?.setData("text/plain", node.path);
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
  }

  function canDrop(): boolean {
    const from = drag.path;
    if (!from) return false;
    const target = dropFolder(node.path, node.kind);
    return from !== node.path && !(target + "/").startsWith(from + "/") && dropFolder(from, "request") !== target;
  }

  function onDragOver(e: DragEvent) {
    if (!canDrop()) return;
    e.preventDefault();
    e.stopPropagation();
    drag.over = node.path;
  }

  function onDrop(e: DragEvent) {
    e.preventDefault();
    e.stopPropagation();
    const from = drag.path;
    drag.path = drag.over = null;
    if (from && canDropFrom(from)) store.moveItem(from, dropFolder(node.path, node.kind));
  }

  function canDropFrom(from: string) {
    const target = dropFolder(node.path, node.kind);
    return from !== node.path && !(target + "/").startsWith(from + "/");
  }
</script>

<li>
  <div
    class="row"
    class:active
    class:drop={dropHere}
    class:preview={active && store.activeTab?.preview}
    style:padding-left="{6 + depth * 14}px"
    role="treeitem"
    aria-selected={active}
    aria-expanded={node.kind === "folder" ? expanded : undefined}
    tabindex="0"
    title={node.path}
    data-tree-row
    data-testid="tree-{node.kind}-{node.path}"
    draggable="true"
    onclick={() => activate(false)}
    ondblclick={() => node.kind === "request" && activate(true)}
    oncontextmenu={(e) => store.openMenu(e, menuItems())}
    onkeydown={onKey}
    ondragstart={onDragStart}
    ondragend={() => (drag.path = drag.over = null)}
    ondragover={onDragOver}
    ondragleave={() => drag.over === node.path && (drag.over = null)}
    ondrop={onDrop}
  >
    {#if node.kind === "folder"}
      <span class="chev" class:open={expanded}><Icon name="caret-right" size={12} /></span>
      <span class="ficon"><Icon name={expanded ? "folder-open" : "folder"} size={16} /></span>
      <span class="name"><Highlight text={node.name} query={store.treeFilter} /></span>
      <span class="count">{count}</span>
    {:else}
      <span class="method" style:--m={methodColor(node.method)}>{node.method === "DELETE" ? "DEL" : node.method}</span>
      <span class="name"><Highlight text={node.name} query={store.treeFilter} /></span>
    {/if}
    {#if mark}<span class="git-dot {mark}" title={mark === "untracked" || mark === "added" ? t("Novo (fora do último commit)") : mark === "deleted" ? t("Apagado") : t("Alterado desde o último commit")}></span>{/if}
    <button
      class="more"
      tabindex="-1"
      onclick={(e) => store.openMenu(e, menuItems())}
      aria-label={t("Ações")}
      data-testid="tree-menu-{node.path}"><Icon name="more" size={16} /></button
    >
  </div>
  {#if node.kind === "folder" && expanded}
    <ul role="group">
      {#each node.children as child (child.path)}
        <TreeItem node={child} depth={depth + 1} />
      {/each}
    </ul>
  {/if}
</li>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    height: var(--row-h);
    margin: 0 6px;
    padding-right: 2px;
    border-radius: var(--radius);
    cursor: pointer;
    user-select: none;
    color: var(--text);
  }

  .row:hover {
    background: var(--btn);
  }

  .row:focus-visible {
    outline: none;
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  /* Linha ativa: só a cor de seleção, sem barra de destaque (como no Spider). */
  .row.active {
    background: var(--selection-bg);
    color: var(--selection-fg);
  }

  .row.active .ficon,
  .row.active .count,
  .row.active .more {
    color: inherit;
  }

  .row.preview .name {
    font-style: italic;
  }

  .row.drop {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .name {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .row.active .name {
    font-weight: 600;
  }

  .chev {
    display: inline-flex;
    width: 12px;
    color: var(--faint);
    transition: transform 0.12s;
  }

  .chev.open {
    transform: rotate(90deg);
  }

  .ficon {
    display: inline-flex;
    color: var(--muted);
  }

  .git-dot {
    flex: none;
    width: 7px;
    height: 7px;
    margin: 0 4px;
    border-radius: 50%;
    background: var(--warn);
  }

  .git-dot.untracked,
  .git-dot.added {
    background: var(--ok);
  }

  .git-dot.deleted {
    background: var(--danger);
  }

  .count {
    font-size: 11px;
    color: var(--faint);
    padding: 0 4px;
  }

  .method {
    flex: none;
    width: 38px;
    text-align: center;
    font-family: var(--mono);
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    padding: 1px 0;
    border-radius: 4px;
    color: var(--m);
    background: color-mix(in srgb, var(--m) 13%, transparent);
  }

  .more {
    display: inline-flex;
    border: 0;
    background: none;
    color: var(--muted);
    padding: 2px 4px;
    border-radius: 4px;
    visibility: hidden;
  }

  .more:hover {
    color: var(--text);
    background: var(--surface-3);
  }

  .row:hover .more,
  .row:focus-within .more {
    visibility: visible;
  }

  .row:hover .count,
  .row:focus-within .count {
    display: none;
  }
</style>
