<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "$lib/components/Icon.svelte";
  import Modal from "$lib/components/Modal.svelte";
  import ContextMenu from "$lib/components/ContextMenu.svelte";
  import Palette from "$lib/components/Palette.svelte";
  import RequestEditor from "$lib/components/RequestEditor.svelte";
  import Sidebar from "$lib/components/Sidebar.svelte";
  import TabBar from "$lib/components/TabBar.svelte";
  import Toasts from "$lib/components/Toasts.svelte";
  import EnvironmentsView from "$lib/views/EnvironmentsView.svelte";
  import FolderView from "$lib/views/FolderView.svelte";
  import HistoryView from "$lib/views/HistoryView.svelte";
  import MockView from "$lib/views/MockView.svelte";
  import MonitorsView from "$lib/views/MonitorsView.svelte";
  import RunnerView from "$lib/views/RunnerView.svelte";
  import SettingsView from "$lib/views/SettingsView.svelte";
  import WebhookView from "$lib/views/WebhookView.svelte";
  import Welcome from "$lib/views/Welcome.svelte";
  import { store, isDirty, type View } from "$lib/store.svelte";
  import { ui } from "$lib/ui.svelte";

  const NAV: [View, string, string][] = [
    ["requests", "requests", "Requisições"],
    ["environments", "environments", "Ambientes"],
    ["runner", "runner", "Runner"],
    ["mock", "mock", "Mock server"],
    ["webhook", "webhook", "Webhooks"],
    ["monitors", "monitors", "Monitors"],
    ["history", "history", "Histórico"],
    ["settings", "settings", "Ajustes"],
  ];

  onMount(() => {
    ui.init();
    store.init();
  });

  const tab = $derived(store.activeTab);

  $effect(() => {
    document.body.classList.toggle("recording", store.recording);
  });

  // Variáveis da aba ativa (destaque e autocompletar de {{...}}).
  $effect(() => {
    void store.activeTab?.path;
    void store.activeEnv;
    void store.envVersion;
    store.refreshVars();
  });

  $effect(() => {
    const t = store.activeTab;
    const ws = store.workspace?.name;
    document.title = [t ? `${isDirty(t) ? "• " : ""}${t.name}` : null, ws, "Raven"].filter(Boolean).join(" — ");
  });

  function onKeydown(e: KeyboardEvent) {
    if (store.dialog) return;
    const mod = e.ctrlKey || e.metaKey;
    if (!mod) return;
    const key = e.key.toLowerCase();
    if (key === "k" || (key === "p" && !e.shiftKey)) {
      const mode = key === "k" ? "commands" : "requests";
      store.palette = store.palette === mode ? null : mode;
      e.preventDefault();
      return;
    }
    if (store.palette || store.menu) return;
    if (key === "l" && store.activeTab && store.view === "requests") {
      const el = document.querySelector<HTMLInputElement>('[data-testid="url-input"]');
      el?.focus();
      el?.select();
      e.preventDefault();
      return;
    }
    if (key === "t" && e.shiftKey) {
      store.reopenClosed();
      e.preventDefault();
      return;
    }
    if (key === "=" || key === "+") {
      ui.zoomIn();
      e.preventDefault();
      return;
    }
    if (key === "-") {
      ui.zoomOut();
      e.preventDefault();
      return;
    }
    if (key === "0") {
      ui.zoomReset();
      e.preventDefault();
      return;
    }
    const t = store.activeTab;
    if (key === "enter" && t) store.send(t);
    else if (key === "s" && t) {
      if (t.path) store.saveTab(t);
      else document.querySelector<HTMLButtonElement>('[data-testid="save-button"]')?.click();
    } else if (key === "t" || key === "n") store.newScratch();
    else if (key === "w" && t) store.closeTab(t.id);
    else if (/^[1-8]$/.test(key) && store.workspace) store.view = NAV[Number(key) - 1][0];
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if !store.ready}
  <div class="loading">Raven</div>
{:else if !store.workspace && store.tabs.length === 0}
  <Welcome />
{:else}
  <div class="app" class:no-ws={!store.workspace}>
    {#if store.workspace}
      <nav class="rail" aria-label="Seções">
        {#each NAV as [view, icon, label] (view)}
          <button
            class:active={store.view === view || (view === "requests" && store.view === "folder")}
            onclick={() => (store.view = view)}
            title="{label} (Ctrl+{NAV.findIndex((n) => n[0] === view) + 1})"
            aria-label={label}
            data-testid="nav-{view}"
          >
            <Icon name={icon} />
            {#if view === "mock" && store.mock?.running}<span class="live"></span>{/if}
            {#if view === "webhook" && store.webhook?.running}<span class="live"></span>{/if}
          </button>
        {/each}
      </nav>
      <Sidebar />
    {/if}

    <main class="main">
      {#if store.view === "requests" || !store.workspace}
        <TabBar />
        {#if tab}
          {#key tab.id}
            <RequestEditor {tab} />
          {/key}
        {:else}
          <div class="empty-main">
            <p>Abra uma requisição na lateral ou crie uma nova.</p>
            <p class="muted"><kbd>Ctrl</kbd> + <kbd>T</kbd> nova avulsa · <kbd>Ctrl</kbd> + <kbd>Enter</kbd> envia · <kbd>Ctrl</kbd> + <kbd>S</kbd> salva</p>
          </div>
        {/if}
      {:else if store.view === "environments"}
        <EnvironmentsView />
      {:else if store.view === "folder"}
        {#key store.folderPath}<FolderView />{/key}
      {:else if store.view === "runner"}
        <RunnerView />
      {:else if store.view === "mock"}
        <MockView />
      {:else if store.view === "webhook"}
        <WebhookView />
      {:else if store.view === "monitors"}
        <MonitorsView />
      {:else if store.view === "history"}
        <HistoryView />
      {:else if store.view === "settings"}
        <SettingsView />
      {/if}
    </main>

    <footer class="status" data-testid="statusbar">
      {#if store.workspace}
        <span data-testid="status-env">ambiente: <strong>{store.activeEnv ?? "nenhum"}</strong></span>
        {#if store.mock?.running}<span class="on" data-testid="status-mock">mock :{store.mock.port}</span>{/if}
        {#if store.webhook?.running}<span class="on" data-testid="status-webhook">webhook :{store.webhook.port}</span>{/if}
        {#if store.monitors.some((m) => m.running)}<span>{store.monitors.filter((m) => m.running).length} monitor(es)</span>{/if}
      {:else}
        <span>sem workspace</span>
      {/if}
      <span class="spacer"></span>
      {#if store.aiActivity}<span class="ai" data-testid="status-ai">IA {store.aiActivity.text}</span>{/if}
      {#if store.mcp?.running}<span class="on" data-testid="status-mcp">MCP ligado</span>{/if}
      {#if store.recording}<span class="rec" data-testid="status-recording">● gravando</span>{/if}
    </footer>
  </div>
{/if}

<Modal />
<Palette />
<ContextMenu />
<Toasts />

<style>
  .loading {
    height: 100vh;
    display: grid;
    place-items: center;
    color: var(--muted);
    font-weight: 600;
  }

  .app {
    display: grid;
    grid-template-columns: 48px 268px minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) 24px;
    height: 100vh;
  }

  .app.no-ws {
    grid-template-columns: minmax(0, 1fr);
  }

  .rail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 8px 0;
    background: var(--rail);
    border-right: 1px solid var(--border);
  }

  .rail button {
    position: relative;
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--faint);
    transition: color 0.12s, background 0.12s;
  }

  .rail button:hover {
    color: var(--text);
    background: var(--surface-2);
  }

  .rail button.active {
    color: var(--accent-fg);
    background: var(--accent-soft);
  }

  .rail button.active::before {
    content: "";
    position: absolute;
    left: -6px;
    top: 8px;
    bottom: 8px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--accent);
  }

  .live {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
  }

  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--surface);
  }

  .empty-main {
    flex: 1;
    display: grid;
    place-content: center;
    text-align: center;
    color: var(--text);
  }

  .status {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0 12px;
    font-size: 11.5px;
    color: var(--muted);
    background: var(--rail);
    border-top: 1px solid var(--border);
  }

  .status .on::before {
    content: "●";
    color: var(--ok);
    margin-right: 4px;
  }

  .status .ai {
    color: var(--accent-fg);
    max-width: 40ch;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status .rec {
    color: var(--danger);
    font-weight: 600;
  }

  .spacer {
    flex: 1;
  }

</style>
