<script lang="ts">
  import { assistant } from "$lib/assistant.svelte";
  import { cloud } from "$lib/cloud.svelte";
  import { setup } from "$lib/setup.svelte";
  import SetupWizard from "$lib/components/SetupWizard.svelte";
  import AssistantPanel from "$lib/components/AssistantPanel.svelte";
  import { i18n, t } from "$lib/i18n.svelte";
  import { onMount, untrack } from "svelte";
  import Icon from "$lib/components/Icon.svelte";
  import CodeDialog from "$lib/components/CodeDialog.svelte";
  import CompareDialog from "$lib/components/CompareDialog.svelte";
  import EmptyState from "$lib/components/EmptyState.svelte";
  import GitDialog from "$lib/components/GitDialog.svelte";
  import DocsView from "$lib/views/DocsView.svelte";
  import Modal from "$lib/components/Modal.svelte";
  import ContextMenu from "$lib/components/ContextMenu.svelte";
  import Palette from "$lib/components/Palette.svelte";
  import RequestEditor from "$lib/components/RequestEditor.svelte";
  import SettingsWindow from "$lib/components/SettingsWindow.svelte";
  import Sidebar from "$lib/components/Sidebar.svelte";
  import TabBar from "$lib/components/TabBar.svelte";
  import Toasts from "$lib/components/Toasts.svelte";
  import UpdatePrompt from "$lib/components/UpdatePrompt.svelte";
  import { updater } from "$lib/update.svelte";
  import Toolbar from "$lib/components/Toolbar.svelte";
  import EnvironmentsView from "$lib/views/EnvironmentsView.svelte";
  import FolderView from "$lib/views/FolderView.svelte";
  import HistoryView from "$lib/views/HistoryView.svelte";
  import MockView from "$lib/views/MockView.svelte";
  import MonitorsView from "$lib/views/MonitorsView.svelte";
  import RunnerView from "$lib/views/RunnerView.svelte";
  import WebhookView from "$lib/views/WebhookView.svelte";
  import Welcome from "$lib/views/Welcome.svelte";
  import { store, isDirty, type View } from "$lib/store.svelte";
  import { ui } from "$lib/ui.svelte";
  import { actionFor, comboFromEvent, shortcut } from "$lib/keymap";
  import { buildMenu } from "$lib/menu";
  import { create as createWs, importAny, open as openWs } from "$lib/workspace-actions";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "$lib/api";
  import { settingsWin } from "$lib/settings-window.svelte";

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

  // Versão nova: procura uma vez quando o app fica pronto (o aviso não bloqueia).
  let updateChecked = false;
  $effect(() => {
    if (!store.ready || updateChecked) return;
    updateChecked = true;
    void updater.check(false);
  });

  // Os Ajustes são uma janela, não uma tela: quem pede `store.view = "settings"` (paleta,
  // assistente) abre a janela, e a tela de trás continua a que estava. `settingsFocus`
  // escolhe a seção ("ai", "account"…).
  let lastView: View = "requests";
  $effect(() => {
    const v = store.view;
    const focus = store.settingsFocus;
    if (v !== "settings" && !focus) {
      lastView = v;
      return;
    }
    untrack(() => {
      settingsWin.show(focus);
      store.settingsFocus = null;
      if (v === "settings") store.view = lastView;
    });
  });

  onMount(() => {
    listen<string>("menu", (e) => menuAction(e.payload));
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

  /** Aba seguinte (+1) ou anterior (-1), dando a volta. */
  function cycleTab(delta: number): boolean {
    const tabs = store.tabs;
    if (!tabs.length) return false;
    const i = tabs.findIndex((x) => x.id === store.activeTabId);
    store.activeTabId = tabs[(i + delta + tabs.length) % tabs.length].id;
    store.view = "requests";
    return true;
  }

  /** Executa a ação do atalho; `false` = não se aplica agora (a tecla segue adiante). */
  function run(id: string): boolean {
    const at = store.activeTab;
    switch (id) {
      case "palette":
      case "quick-open": {
        const mode = id === "palette" ? "commands" : "requests";
        store.palette = store.palette === mode ? null : mode;
        return true;
      }
      case "assistant":
        assistant.toggle();
        return true;
      case "settings":
        settingsWin.show();
        return true;
      case "quit":
        api.quit();
        return true;
      case "send":
        if (!at) return false;
        store.send(at);
        return true;
      case "save":
        if (!at) return false;
        if (at.path) store.saveTab(at);
        else document.querySelector<HTMLButtonElement>('[data-testid="save-button"]')?.click();
        return true;
      case "new-tab":
        store.newScratch();
        return true;
      case "close-tab":
        if (!at) return false;
        store.closeTab(at.id);
        return true;
      case "reopen-tab":
        store.reopenClosed();
        return true;
      case "next-tab":
        return cycleTab(1);
      case "prev-tab":
        return cycleTab(-1);
      case "focus-url": {
        if (!at || store.view !== "requests") return false;
        const el = document.querySelector<HTMLInputElement>('[data-testid="url-input"]');
        el?.focus();
        el?.select();
        return true;
      }
      case "code":
        if (!at) return false;
        store.codeFor = at.id;
        return true;
      case "filter-tree":
        store.view = "requests";
        setTimeout(() => document.querySelector<HTMLInputElement>('[data-testid="tree-filter"]')?.focus());
        return true;
      case "zoom-in":
        ui.zoomIn();
        return true;
      case "zoom-out":
        ui.zoomOut();
        return true;
      case "zoom-reset":
        ui.zoomReset();
        return true;
    }
    if (id.startsWith("view-")) {
      store.view = id.slice(5) as View;
      // Ir para uma tela pelo teclado fecha a janela de Ajustes (ela ficaria na frente).
      settingsWin.close();
      return true;
    }
    return false;
  }

  /** Item da barra de menus: as ações da tabela de atalhos e as que só existem no menu. */
  function menuAction(id: string) {
    if (id === "quit") return void api.quit();
    if (store.dialog || setup.open) return;
    switch (id) {
      case "open-workspace":
        return void openWs();
      case "create-workspace":
        return void createWs();
      case "import":
        return void importAny();
      case "close-workspace":
        return void api.closeWorkspace();
      case "toggle-menu":
        ui.menuBar = !ui.menuBar;
        return;
      case "setup":
        return setup.show(0);
      case "shortcuts":
        return settingsWin.show("shortcuts");
      case "about":
        return settingsWin.show("about");
      case "site":
        return void api.openSite();
      case "check-update":
        return void updater.check(true);
    }
    run(id);
  }

  // Barra de menus nativa: refeita quando muda o idioma, o workspace ou a aba.
  $effect(() => {
    const spec = buildMenu(!!store.workspace, !!store.activeTab, ui.menuBar);
    void i18n.lang;
    api.setMenu(spec, ui.menuBar, ui.resolved !== "light").catch(() => {});
  });

  // Cor de destaque do sistema: lida uma vez quando escolhida.
  $effect(() => {
    if (ui.accent === "system" && ui.systemAccent === null)
      api.systemAccent().then((c) => (ui.systemAccent = c ?? ""));
  });

  // Atalhos: a tabela fica em $lib/keymap (o usuário pode trocar em Ajustes › Atalhos).
  function onKeydown(e: KeyboardEvent) {
    if (store.dialog || setup.open || settingsWin.recording) return;
    if (!(e.ctrlKey || e.metaKey)) return;
    const combo = comboFromEvent(e);
    const action = combo ? actionFor(combo) : undefined;
    if (!action) return;
    if (!action.global && (store.palette || store.menu)) return;
    if (action.workspace && !store.workspace) return;
    if (run(action.id)) e.preventDefault();
  }

  const emptyKeys = $derived([
    { keys: shortcut("new-tab"), label: t("Nova requisição avulsa") },
    { keys: shortcut("quick-open"), label: t("Abrir requisição…") },
    { keys: shortcut("palette"), label: t("Paleta de comandos") },
    { keys: shortcut("filter-tree"), label: t("Filtrar a árvore") },
  ]);
</script>

<svelte:window onkeydown={onKeydown} />

{#if !store.ready}
  <div class="loading">Raven</div>
{:else if !store.workspace && store.tabs.length === 0}
  <div class="start">
    <Toolbar />
    <Welcome />
  </div>
{:else}
  <div class="app" class:no-ws={!store.workspace} class:with-ai={assistant.open} style:--ai-w="{assistant.width}px" style:--side-w="{ui.side}px">
    <Toolbar />

    {#if store.workspace}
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
          <EmptyState plain icon="send" title={t("Nenhuma requisição aberta")} shortcuts={emptyKeys} testid="empty-main">
            {t("Abra uma requisição na lateral ou crie uma nova.")}
          </EmptyState>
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
      {#if store.aiActivity}<span class="ai" data-testid="status-ai">{t("IA")} {store.aiActivity.text}</span>{/if}
      {#if store.recording}<span class="rec" data-testid="status-recording">● {t("gravando")}</span>{/if}
      {#if store.mcp?.running}<button class="sb on" onclick={() => settingsWin.show("mcp")} data-testid="status-mcp">{t("MCP ligado")}</button>{/if}
      {#if ui.zoom !== 1}<button class="sb" onclick={() => ui.zoomReset()} title={t("Voltar a 100% (Ctrl+0)")}>{Math.round(ui.zoom * 100)}%</button>{/if}
      <button
        class="sb"
        class:active={assistant.open}
        onclick={() => assistant.toggle()}
        title={`${t("Assistente")} (${shortcut("assistant")})`}
        aria-label={t("Assistente")}
        data-testid="status-assistant"
      >
        <Icon name="robot" size={14} />{#if assistant.waiting}<span class="count">{assistant.waiting}</span>{:else if assistant.visibleSuggestions.length && !assistant.open}<span class="count soft">{assistant.visibleSuggestions.length}</span>{/if}
      </button>
    </footer>
  </div>
{/if}

<SettingsWindow />
<SetupWizard />
<Modal />
<Palette />
<CodeDialog />
<CompareDialog />
<GitDialog />
<ContextMenu />
<UpdatePrompt />
<Toasts />

<style>
  .loading {
    height: calc(100vh / var(--zoom, 1));
    display: grid;
    place-items: center;
    color: var(--muted);
    font-weight: 600;
  }

  /* Tela inicial: a barra de ferramentas também aparece (⌘ e ⚙). */
  .start {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    height: calc(100vh / var(--zoom, 1));
  }

  /* Barra de ferramentas · lateral (redimensionável) | área principal [| assistente] · status. */
  .app {
    display: grid;
    grid-template-columns: var(--side-w, 230px) minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr) auto;
    height: calc(100vh / var(--zoom, 1));
  }

  .app.no-ws {
    grid-template-columns: minmax(0, 1fr);
  }

  .app.with-ai {
    grid-template-columns: var(--side-w, 230px) minmax(0, 1fr) var(--ai-w);
  }

  .app.no-ws.with-ai {
    grid-template-columns: minmax(0, 1fr) var(--ai-w);
  }

  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--surface);
  }

  .status {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    padding: 3px 8px;
    font-size: 12px;
    color: var(--muted);
    background: var(--rail);
    border-top: 1px solid var(--border);
  }

  .sb {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 6px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: inherit;
    font: inherit;
  }

  button.sb:hover {
    background: var(--btn);
    color: var(--text);
  }

  .sb.active {
    color: var(--accent-fg);
  }

  .sb .none {
    color: var(--faint);
  }

  .status .on::before {
    content: "●";
    color: var(--ok);
    margin-right: 4px;
  }

  /* Robô + número, em texto (como no Spider), sem pílula. */
  .count {
    color: var(--accent-fg);
    font-weight: 600;
  }

  .count.soft {
    color: var(--muted);
    font-weight: 400;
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
