<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import TreeItem from "./TreeItem.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { methodColor } from "$lib/format";
  import type { TreeNode } from "$lib/types";

  let { node, depth = 0 }: { node: TreeNode; depth?: number } = $props();

  let open = $state(true);
  let menu = $state(false);

  const active = $derived(node.kind === "request" && store.activeTab?.path === node.path);

  async function rename() {
    menu = false;
    const name = await store.ask("Novo nome", node.name, "Renomear");
    if (!name || name === node.name) return;
    const to = await store.attempt(() => api.renameItem(node.path, name));
    if (to) store.movePaths(node.path, to);
  }

  async function remove() {
    menu = false;
    const what = node.kind === "folder" ? `a pasta "${node.name}" e tudo dentro dela` : `"${node.name}"`;
    if (!(await store.confirm(`Apagar ${what}?`, "Apagar"))) return;
    await store.attempt(() => api.deleteItem(node.path));
  }

  async function newFolder() {
    menu = false;
    const name = await store.ask("Nome da pasta", "", "Criar");
    if (name) await store.attempt(() => api.createFolder(node.path, name));
  }

  function settings() {
    menu = false;
    store.folderPath = node.path;
    store.view = "folder";
  }
</script>

<li>
  <div
    class="row"
    class:active
    style:padding-left="{8 + depth * 14}px"
    data-testid="tree-{node.kind}-{node.path}"
  >
    {#if node.kind === "folder"}
      <button class="main" onclick={() => (open = !open)} aria-expanded={open} title={node.path}>
        <span class="chev" class:open>›</span>
        <span class="name">{node.name}</span>
      </button>
    {:else}
      <button class="main" onclick={() => store.openRequest(node.path)} title={node.path}>
        <span class="method" style:color={methodColor(node.method)}>{node.method}</span>
        <span class="name">{node.name}</span>
      </button>
    {/if}
    <button class="more" onclick={() => (menu = !menu)} aria-label="Ações" data-testid="tree-menu-{node.path}"><Icon name="more" size={16} /></button>
  </div>
  {#if menu}
    <div class="menu" role="menu" style:margin-left="{8 + depth * 14}px">
      {#if node.kind === "folder"}
        <button role="menuitem" onclick={() => { menu = false; store.createRequestIn(node.path); }} data-testid="menu-new-request">Nova requisição</button>
        <button role="menuitem" onclick={newFolder} data-testid="menu-new-folder">Nova pasta</button>
        <button role="menuitem" onclick={() => { menu = false; store.runTarget(node.path); }} data-testid="menu-run">Rodar testes</button>
        <button role="menuitem" onclick={settings} data-testid="menu-folder-settings">Variáveis, headers e scripts</button>
      {:else}
        <button role="menuitem" onclick={() => { menu = false; store.runTarget(node.path); }} data-testid="menu-run">Rodar testes</button>
      {/if}
      <button role="menuitem" onclick={rename} data-testid="menu-rename">Renomear</button>
      <button role="menuitem" class="danger" onclick={remove} data-testid="menu-delete">Apagar</button>
    </div>
  {/if}
  {#if node.kind === "folder" && open}
    <ul>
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
    display: flex;
    align-items: center;
    border-radius: var(--radius);
    margin: 0 6px;
  }

  .row:hover,
  .row.active {
    background: var(--surface-2);
  }

  .row.active .name {
    font-weight: 600;
  }

  .main {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    border: 0;
    background: none;
    text-align: left;
    padding: 4px 4px;
  }

  .name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .chev {
    display: inline-block;
    width: 10px;
    color: var(--muted);
    transition: transform 0.12s;
  }

  .chev.open {
    transform: rotate(90deg);
  }

  .method {
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 700;
    width: 40px;
    flex: none;
  }

  .more {
    border: 0;
    background: none;
    color: var(--muted);
    visibility: hidden;
    padding: 2px 6px;
  }

  .row:hover .more,
  .row:focus-within .more {
    visibility: visible;
  }

  .menu {
    display: flex;
    flex-direction: column;
    margin: 2px 6px 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }

  .menu button {
    border: 0;
    background: none;
    text-align: left;
    padding: 6px 10px;
    font-size: 13px;
  }

  .menu button:hover {
    background: var(--surface-2);
  }

  .menu .danger {
    color: var(--danger);
  }
</style>
