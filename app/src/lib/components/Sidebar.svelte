<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import TreeItem from "./TreeItem.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";

  async function newFolder() {
    const name = await store.ask("Nome da pasta", "", "Criar");
    if (name) await store.attempt(() => api.createFolder("", name));
  }
</script>

<aside class="sidebar">
  <div class="ws">
    <span class="ws-name" title={store.workspace?.root} data-testid="workspace-name">{store.workspace?.name}</span>
    <button class="icon" title="Trocar de workspace" onclick={() => api.closeWorkspace()} data-testid="workspace-close"><Icon name="switch" size={16} /></button>
  </div>

  <label class="env">
    <span>Ambiente</span>
    <select
      class="field"
      value={store.activeEnv ?? ""}
      onchange={(e) => store.setEnvironment((e.currentTarget as HTMLSelectElement).value || null)}
      data-testid="env-select"
    >
      <option value="">Sem ambiente</option>
      {#each store.environments as env (env)}
        <option value={env}>{env}</option>
      {/each}
    </select>
    <button
      class="icon"
      title="Editar ambientes"
      onclick={() => {
        store.envSelected = store.activeEnv ?? store.environments[0] ?? null;
        store.view = "environments";
      }}
      data-testid="env-edit"><Icon name="pencil" size={15} /></button
    >
  </label>

  <div class="head">
    <span>Collections</span>
    <div class="actions">
      <button class="icon" title="Nova requisição" onclick={() => store.createRequestIn("")} data-testid="tree-new-request"><Icon name="plus" size={16} /></button>
      <button class="icon" title="Nova pasta" onclick={newFolder} data-testid="tree-new-folder"><Icon name="folder-plus" size={16} /></button>
      <button class="icon" title="Rodar tudo" onclick={() => store.runTarget("")} data-testid="tree-run-all"><Icon name="play" size={14} /></button>
    </div>
  </div>

  <nav class="tree" data-testid="tree">
    {#if store.tree.length}
      <ul>
        {#each store.tree as node (node.path)}
          <TreeItem {node} />
        {/each}
      </ul>
    {:else}
      <p class="empty">
        Nenhuma requisição ainda. Crie uma com o botão + acima ou importe do Postman em Ajustes.
      </p>
    {/if}
  </nav>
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
    justify-content: space-between;
    gap: 8px;
    padding: 12px 12px 8px;
  }

  .ws-name {
    font-weight: 700;
    font-size: 15px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .env {
    display: grid;
    grid-template-columns: 1fr 28px;
    gap: 4px 6px;
    padding: 0 12px 12px;
    border-bottom: 1px solid var(--border);
  }

  .env span {
    grid-column: 1 / -1;
    font-size: 12px;
    color: var(--muted);
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px 6px;
    font-size: 12px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .actions {
    display: flex;
    gap: 2px;
  }

  .tree {
    flex: 1;
    overflow: auto;
    padding-bottom: 12px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .empty {
    padding: 12px;
    font-size: 13px;
  }
</style>
