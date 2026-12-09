<script lang="ts">
  import { assistant } from "$lib/assistant.svelte";
  import { cloud } from "$lib/cloud.svelte";
  import { setup } from "$lib/setup.svelte";
  import SetupWizard from "$lib/components/SetupWizard.svelte";
  import AssistantPanel from "$lib/components/AssistantPanel.svelte";
  import { i18n, t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import Icon from "$lib/components/Icon.svelte";
  import CodeDialog from "$lib/components/CodeDialog.svelte";
  import CompareDialog from "$lib/components/CompareDialog.svelte";
  import GitDialog from "$lib/components/GitDialog.svelte";
  import DocsView from "$lib/views/DocsView.svelte";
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

  // Sugestões do assistente acompanham a árvore, os ambientes e os monitors.
  $effect(() => {
    void store.tree;
    void store.environments;
    void store.activeEnv;
    void store.monitors.map((m) => m.results[0]?.ts);
    assistant.refreshSuggestions(store.workspace?.root ?? null);
  });

  // Assistente de primeira execução: decide uma vez, quando o app fica pronto.
  let setupChecked = false;
  $effect(() => {
    if (!store.ready || setupChecked) return;
    setupChecked = true;
    if (setup.start(store.recent.length > 0, store.setupDisabled) === "new-feature")
      store.toast("info", t("Novo: um assistente de configuração (conta Google, IA, MCP). Abra pela paleta: Ctrl+K → “Configurar o Raven”."));
  });

  onMount(() => {
    ui.init();
    document.documentElement.lang = i18n.locale;
    store.init();
    assistant.init();
    cloud.init();
    // Commit ou checkout feito no terminal aparece ao voltar para a janela.
    const onFocus = () => store.refreshGit();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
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
    const at = store.activeTab;
    const ws = store.workspace?.name;
    document.title = [at ? `${isDirty(at) ? "• " : ""}${at.name}` : null, ws, "Raven"].filter(Boolean).join(" — ");
  });

  function envMenu(e: MouseEvent) {
    store.openMenu(e, [
      { label: t("Nenhum"), icon: store.activeEnv === null ? "check" : undefined, run: () => store.setEnvironment(null) },
      ...store.environments.map((name) => ({
        label: name,
        icon: store.activeEnv === name ? "check" : "globe",
        run: () => store.setEnvironment(name),
      })),
      { label: t("Editar ambientes…"), icon: "environments", separator: true, run: () => (store.view = "environments") },
    ]);
  }

  function onKeydown(e: KeyboardEvent) {
    if (store.dialog || setup.open) return;
    const mod = e.ctrlKey || e.metaKey;
    if (!mod) return;
    const key = e.key.toLowerCase();
    if (key === "k" || (key === "p" && !e.shiftKey)) {
      const mode = key === "k" ? "commands" : "requests";
      store.palette = store.palette === mode ? null : mode;
      e.preventDefault();
      return;
    }
    if (key === "i" && e.shiftKey) {
      assistant.toggle();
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
    if (key === "c" && e.shiftKey && store.activeTab) {
      store.codeFor = store.activeTab.id;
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
    const at = store.activeTab;
    if (key === "enter" && at) store.send(at);
    else if (key === "s" && at) {
      if (at.path) store.saveTab(at);
      else document.querySelector<HTMLButtonElement>('[data-testid="save-button"]')?.click();
    } else if (key === "t" || key === "n") store.newScratch();
    else if (key === "w" && at) store.closeTab(at.id);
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
  <div class="app" class:no-ws={!store.workspace} class:with-ai={assistant.open} style:--ai-w="{assistant.width}px">
    {#if store.workspace}
      <nav class="rail" aria-label={t("Seções")}>
        {#each NAV as [view, icon, label] (view)}
          <button
            class:active={store.view === view || (view === "requests" && (store.view === "folder" || store.view === "docs"))}
            onclick={() => (store.view = view)}
            title="{t(label)} (Ctrl+{NAV.findIndex((n) => n[0] === view) + 1})"
            aria-label={t(label)}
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
            <p>{t("Abra uma requisição na lateral ou crie uma nova.")}</p>
            <p class="muted"><kbd>Ctrl</kbd> + <kbd>T</kbd> {t("nova avulsa")} · <kbd>Ctrl</kbd> + <kbd>Enter</kbd> {t("envia")} · <kbd>Ctrl</kbd> + <kbd>S</kbd> {t("salva")}</p>
          </div>
        {/if}
      {:else if store.view === "environments"}
        <EnvironmentsView />
      {:else if store.view === "docs"}
        <DocsView />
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

    {#if assistant.open}<AssistantPanel />{/if}

    <footer class="status" data-testid="statusbar">
      {#if store.workspace}
        <button class="sb" onclick={envMenu} title={t("Trocar de ambiente")} data-testid="status-env">
          <Icon name="globe" size={13} />
          <span class:none={!store.activeEnv}>{store.activeEnv ?? t("sem ambiente")}</span>
          <Icon name="caret-up-down" size={11} />
        </button>
        {#if store.mock?.running}<button class="sb on" onclick={() => (store.view = "mock")} data-testid="status-mock">mock :{store.mock.port}</button>{/if}
        {#if store.webhook?.running}<button class="sb on" onclick={() => (store.view = "webhook")} data-testid="status-webhook">webhook :{store.webhook.port}</button>{/if}
        {#if store.monitors.some((m) => m.running)}
          <button class="sb on" onclick={() => (store.view = "monitors")}>{t("{n} monitor(es)", { n: store.monitors.filter((m) => m.running).length })}</button>
        {/if}
      {:else}
        <span class="sb">{t("sem workspace")}</span>
      {/if}
      <span class="spacer"></span>
      <button class="sb" class:on={assistant.open} onclick={() => assistant.toggle()} title={t("Assistente (Ctrl+Shift+I)")} aria-label={t("Assistente")} data-testid="status-assistant">
        <Icon name="robot" size={13} />{#if assistant.waiting}<span class="count-badge">{assistant.waiting}</span>{:else if assistant.visibleSuggestions.length && !assistant.open}<span class="count-badge soft">{assistant.visibleSuggestions.length}</span>{/if}
      </button>
      {#if store.aiActivity}<span class="ai" data-testid="status-ai">{t("IA")} {store.aiActivity.text}</span>{/if}
      {#if store.recording}<span class="rec" data-testid="status-recording">● {t("gravando")}</span>{/if}
      {#if store.mcp?.running}<button class="sb on" onclick={() => (store.view = "settings")} data-testid="status-mcp">{t("MCP ligado")}</button>{/if}
      {#if ui.zoom !== 1}<button class="sb" onclick={() => ui.zoomReset()} title={t("Voltar a 100% (Ctrl+0)")}>{Math.round(ui.zoom * 100)}%</button>{/if}
      <button
        class="sb"
        onclick={() => (ui.theme = ui.resolved === "light" ? "dark" : "light")}
        title={ui.resolved === "light" ? t("Tema escuro") : t("Tema claro")}
        aria-label={t("Alternar tema")}
        data-testid="status-theme"><Icon name={ui.resolved === "light" ? "moon" : "sun"} size={13} /></button
      >
      <button class="sb" onclick={() => (store.palette = "commands")} title={t("Comandos (Ctrl+K)")} aria-label={t("Comandos")}><Icon name="command" size={13} /></button>
    </footer>
  </div>
{/if}

<SetupWizard />
<Modal />
<Palette />
<CodeDialog />
<CompareDialog />
<GitDialog />
<ContextMenu />
<Toasts />

<style>
  .loading {
    height: calc(100vh / var(--zoom, 1));
    display: grid;
    place-items: center;
    color: var(--muted);
    font-weight: 600;
  }

  .app {
    display: grid;
    grid-template-columns: 48px 268px minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) 24px;
    height: calc(100vh / var(--zoom, 1));
  }

  .app.no-ws {
    grid-template-columns: minmax(0, 1fr);
  }

  .app.with-ai {
    grid-template-columns: 48px 268px minmax(0, 1fr) var(--ai-w);
  }

  .app.no-ws.with-ai {
    grid-template-columns: minmax(0, 1fr) var(--ai-w);
  }

  .count-badge.soft {
    background: var(--surface-2);
    color: var(--text);
  }

  .count-badge {
    margin-left: 4px;
    min-width: 14px;
    padding: 0 4px;
    border-radius: 999px;
    background: var(--accent);
    color: #fff;
    font-size: 10px;
    line-height: 14px;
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
    gap: 6px;
    padding: 0 6px;
    font-size: 11.5px;
    color: var(--muted);
    background: var(--rail);
    border-top: 1px solid var(--border);
  }

  .sb {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 20px;
    padding: 0 6px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: inherit;
    font: inherit;
  }

  button.sb:hover {
    background: var(--surface-2);
    color: var(--text);
  }

  .sb .none {
    color: var(--faint);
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
