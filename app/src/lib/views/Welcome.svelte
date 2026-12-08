<script lang="ts">
  import { store } from "$lib/store.svelte";
  import { api, pickFolder } from "$lib/api";
  import { baseName } from "$lib/format";

  async function open() {
    const dir = await pickFolder("Abrir workspace (pasta com raven.yaml)");
    if (dir) await store.openWorkspace(dir);
  }

  async function create() {
    const dir = await pickFolder("Pasta do novo workspace");
    if (!dir) return;
    const name = await store.ask("Nome do workspace", baseName(dir), "Criar");
    if (name) await store.createWorkspace(dir, name);
  }

  async function forget(path: string) {
    store.recent = await api.forgetWorkspace(path);
  }
</script>

<div class="welcome" data-testid="welcome">
  <div class="box">
    <h1><img src="/favicon.svg" alt="" class="logo" />Raven</h1>
    <p class="tag">Cliente de API. Sem conta, sem nuvem, sem propaganda. Suas collections são arquivos.</p>
    <div class="actions">
      <button class="btn primary" onclick={open} data-testid="welcome-open">Abrir workspace</button>
      <button class="btn" onclick={create} data-testid="welcome-create">Criar workspace</button>
      <button class="btn" onclick={() => store.newScratch()} data-testid="welcome-scratch">Requisição avulsa</button>
    </div>
    {#if store.recent.length}
      <h2>Recentes</h2>
      <ul data-testid="recent-list">
        {#each store.recent as path (path)}
          <li>
            <button class="recent" onclick={() => store.openWorkspace(path)} data-testid="recent-{baseName(path)}">
              <strong>{baseName(path)}</strong>
              <span class="mono" data-sensitive>{path}</span>
            </button>
            <button class="icon" title="Tirar da lista" onclick={() => forget(path)}>×</button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

<style>
  .welcome {
    height: 100%;
    display: grid;
    place-items: center;
    padding: 24px;
  }

  .box {
    width: min(560px, 100%);
  }

  h1 {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .logo {
    width: 44px;
    height: 44px;
  }

  h1 {
    font-size: 34px;
    margin: 0;
    letter-spacing: -0.02em;
  }

  .tag {
    color: var(--muted);
    margin: 6px 0 22px;
  }

  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  h2 {
    font-size: 13px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    margin: 30px 0 8px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  li {
    display: flex;
    align-items: center;
  }

  .recent {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    border: 0;
    background: none;
    text-align: left;
    padding: 8px 10px;
    border-radius: var(--radius);
    min-width: 0;
  }

  .recent:hover {
    background: var(--surface-2);
  }

  .recent span {
    color: var(--muted);
    font-size: 12px;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
