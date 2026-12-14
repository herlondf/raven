<script lang="ts">
  // Barra de ferramentas do alto (como a do Spider): ícone sobre rótulo, em grupos,
  // e a paleta (⌘) e os Ajustes (⚙) à direita.
  import Icon from "$lib/components/Icon.svelte";
  import { store } from "$lib/store.svelte";
  import { pickImport } from "$lib/api";
  import { create, importAny } from "$lib/workspace-actions";
  import { shortcut } from "$lib/keymap";
  import { settingsWin } from "$lib/settings-window.svelte";
  import { t } from "$lib/i18n.svelte";

  const ws = $derived(!!store.workspace);
  const git = $derived(store.git);

  /** "Rótulo (Ctrl+X)" para o title. */
  function tip(label: string, id?: string): string {
    const k = id ? shortcut(id) : "";
    return k ? `${label} (${k})` : label;
  }

  async function importFile() {
    if (!ws) return importAny();
    const f = await pickImport(t("Importar: Postman, OpenAPI, Insomnia ou HAR"));
    if (f) await store.importInto(f);
  }
</script>

<header class="toolbar" data-testid="toolbar">
  {#if ws}
    <button class="tb" onclick={() => store.createRequestIn("")} title={t("Nova requisição na collection")} data-testid="tb-new">
      <Icon name="file-plus" size={18} /><span>{t("Nova")}</span>
    </button>
  {:else}
    <button class="tb" onclick={create} title={t("Novo workspace…")} data-testid="tb-open">
      <Icon name="folder-plus" size={18} /><span>{t("Novo")}</span>
    </button>
  {/if}
  <button class="tb" onclick={() => store.newScratch()} title={tip(t("Nova requisição avulsa"), "new-tab")} data-testid="tb-scratch">
    <Icon name="lightning" size={18} /><span>{t("Avulsa")}</span>
  </button>
  <button class="tb" onclick={importFile} title={t("Importar…")} data-testid="tb-import">
    <Icon name="import" size={18} /><span>{t("Importar")}</span>
  </button>

  {#if ws}
    <span class="sep" aria-hidden="true"></span>
    <button class="tb" class:on={store.view === "runner"} onclick={() => (store.view = "runner")} title={tip("Runner", "view-runner")} data-testid="tb-runner">
      <Icon name="runner" size={18} /><span>Runner</span>
    </button>
    <button class="tb" class:on={store.view === "mock"} onclick={() => (store.view = "mock")} title={tip("Mock server", "view-mock")} data-testid="tb-mock">
      <Icon name="mock" size={18} /><span>Mock</span>
      {#if store.mock?.running}<span class="live"></span>{/if}
    </button>
    {#if git?.available}
      <span class="sep" aria-hidden="true"></span>
      <button
        class="tb"
        disabled={!git.repo}
        onclick={() => (store.gitOpen = true)}
        title={git.repo ? t("Git: mudanças e commit") : t("Sem git")}
        data-testid="tb-git"
      >
        <Icon name="git" size={18} /><span>Git</span>
        {#if git.files.length}<span class="dot"></span>{/if}
      </button>
    {/if}
  {/if}

  <span class="spacer"></span>

  <button
    class="tb icon-only"
    class:on={store.palette === "commands"}
    onclick={() => (store.palette = store.palette === "commands" ? null : "commands")}
    title={tip(t("Paleta de comandos"), "palette")}
    aria-label={t("Paleta de comandos")}
    data-testid="tb-palette"><Icon name="command" size={18} /></button
  >
  <button
    class="tb icon-only"
    class:on={settingsWin.open}
    onclick={() => settingsWin.toggle()}
    title={tip(t("Ajustes"), "settings")}
    aria-label={t("Ajustes")}
    data-testid="tb-settings"><Icon name="settings" size={18} /></button
  >
</header>

<style>
  .toolbar {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 2px;
    height: 44px;
    padding: 0 8px;
    background: var(--rail);
    border-bottom: 1px solid var(--border);
  }

  :global([data-density="compact"]) .toolbar {
    height: 40px;
  }

  .tb {
    position: relative;
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    min-width: 48px;
    height: 38px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--text);
    font: inherit;
  }

  :global([data-density="compact"]) .tb {
    height: 34px;
  }

  .tb span {
    font-size: 11.5px;
    line-height: 1;
    color: var(--muted);
    white-space: nowrap;
  }

  .tb:hover:not(:disabled) {
    background: var(--btn);
  }

  .tb:hover:not(:disabled) span {
    color: var(--text);
  }

  .tb:active:not(:disabled) {
    background: var(--btn-active);
  }

  .tb.on {
    background: var(--selection-bg);
    color: var(--selection-fg);
  }

  .tb.on span {
    color: var(--selection-fg);
  }

  .tb:disabled {
    opacity: 0.45;
  }

  .tb.icon-only {
    min-width: 34px;
    width: 34px;
    height: 34px;
    padding: 0;
  }

  .sep {
    flex: none;
    width: 1px;
    height: 24px;
    margin: 0 4px;
    background: var(--border);
  }

  .live,
  .dot {
    position: absolute;
    top: 5px;
    right: 9px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }

  .live {
    background: var(--ok);
  }

  .dot {
    background: var(--warn);
  }

  .spacer {
    flex: 1;
  }
</style>
