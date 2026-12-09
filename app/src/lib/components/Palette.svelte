<script lang="ts">
  // Paleta: Ctrl+K ou Ctrl+Shift+P (comandos e requisições) e Ctrl+P (só requisições).
  import { setup } from "$lib/setup.svelte";
  import { updater } from "$lib/update.svelte";
  import { assistant } from "$lib/assistant.svelte";
  import Icon from "./Icon.svelte";
  import Highlight from "./Highlight.svelte";
  import { store, isDirty } from "$lib/store.svelte";
  import { ui } from "$lib/ui.svelte";
  import { shortcut } from "$lib/keymap";
  import { api, pickFolder } from "$lib/api";
  import { allRequests, fuzzy } from "$lib/match";
  import { methodColor } from "$lib/format";
  import { tick } from "svelte";
  import { t } from "$lib/i18n.svelte";

  interface Item {
    id: string;
    group: string;
    label: string;
    detail?: string;
    icon?: string;
    method?: string;
    shortcut?: string;
    run: () => void;
  }

  const RECENT_KEY = "raven.recentCommands";
  let query = $state("");
  let selected = $state(0);
  let input = $state<HTMLInputElement | null>(null);
  let list = $state<HTMLDivElement | null>(null);

  function recent(): string[] {
    try {
      return JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
    } catch {
      return [];
    }
  }

  function focusUrl() {
    setTimeout(() => {
      const el = document.querySelector<HTMLInputElement>('[data-testid="url-input"]');
      el?.focus();
      el?.select();
    });
  }

  /** Fala com a ResponseView da aba ativa (ela ouve "raven:response"). */
  function responseCmd(detail: { mode?: string; focus?: string; save?: boolean }) {
    setTimeout(() => window.dispatchEvent(new CustomEvent("raven:response", { detail })));
  }

  function commands(): Item[] {
    const tab = store.activeTab;
    const ws = !!store.workspace;
    const c: Item[] = [];
    const add = (group: string, id: string, label: string, run: () => void, icon?: string, shortcut?: string, when = true) => {
      // O rótulo é traduzido aqui (a lista é montada ao abrir a paleta) e a busca roda sobre ele.
      if (when) c.push({ id, group, label: t(label), run, icon, shortcut });
    };
    add("Requisição", "send", "Enviar", () => tab && store.send(tab), "send", "Ctrl+Enter", !!tab);
    add("Requisição", "save", "Salvar", () => tab && (tab.path ? store.saveTab(tab) : document.querySelector<HTMLButtonElement>('[data-testid="save-button"]')?.click()), "save", "Ctrl+S", !!tab);
    add("Requisição", "new-scratch", "Nova requisição avulsa", () => store.newScratch(), "plus", "Ctrl+T");
    add("Requisição", "new-request", "Nova requisição na collection", () => store.createRequestIn(""), "file-plus", undefined, ws);
    add("Requisição", "new-folder", "Nova pasta", () => store.newFolderIn(""), "folder-plus", undefined, ws);
    add("Requisição", "close-tab", "Fechar aba", () => tab && store.closeTab(tab.id), "x", "Ctrl+W", !!tab);
    add("Requisição", "reopen-tab", "Reabrir aba fechada", () => store.reopenClosed(), "undo", "Ctrl+Shift+T");
    add("Requisição", "close-saved", "Fechar as abas salvas", () => store.closeTabs(store.tabs.filter((x) => !isDirty(x)).map((x) => x.id)), "x", undefined, store.tabs.length > 0);
    add("Requisição", "duplicate", "Duplicar a requisição atual", () => tab?.path && store.duplicateItem(tab.path), "duplicate", undefined, !!tab?.path);
    add("Requisição", "rename", "Renomear a requisição atual", () => tab?.path && store.renameItem(tab.path, tab.name), "pencil", undefined, !!tab?.path);
    add("Requisição", "run-current", "Rodar testes da requisição atual", () => tab?.path && store.runTarget(tab.path), "play", undefined, !!tab?.path);
    add("Workspace", "docs", "Documentação da API (página gerada)", () => store.showDocs(""), "book", undefined, !!store.workspace);
    add("Workspace", "git", "Git: mudanças e commit", () => (store.gitOpen = true), "git", undefined, !!store.git?.repo);
    add("Requisição", "compare", "Comparar respostas (histórico ou ambientes)", () => tab && (store.compareFor = tab.id), "switch", undefined, !!tab);
    add("Requisição", "code", "Gerar código (curl, fetch, Python, Go, Rust)", () => tab && (store.codeFor = tab.id), "code", "Ctrl+Shift+C", !!tab);
    add("Requisição", "focus-url", "Ir para a URL", () => focusUrl(), "link", "Ctrl+L", !!tab);
    add("Requisição", "cancel", "Cancelar o envio", () => tab && store.cancel(tab), "stop", undefined, !!tab?.sending);
    const r = !!tab?.outcome?.response;
    for (const [sec, label, icon] of [
      ["params", "Params", "list"],
      ["auth", "Auth", "lock"],
      ["headers", "Headers", "list"],
      ["body", "Corpo", "file-text"],
      ["scripts", "Scripts", "code"],
      ["examples", "Exemplos", "book"],
      ["options", "Ajustes da requisição", "settings"],
      ["docs", "Docs da requisição", "book"],
    ])
      add(
        "Requisição",
        `section-${sec}`,
        t("Ir para: {secao}", { secao: t(label) }),
        () => setTimeout(() => window.dispatchEvent(new CustomEvent("raven:section", { detail: sec }))),
        icon,
        undefined,
        !!tab && store.view === "requests",
      );
    add("Resposta", "resp-pretty", "Resposta: formatada", () => responseCmd({ mode: "pretty" }), "code", undefined, r);
    add("Resposta", "resp-tree", "Resposta: árvore do JSON", () => responseCmd({ mode: "tree" }), "tree-structure", undefined, r);
    add("Resposta", "resp-raw", "Resposta: bruta", () => responseCmd({ mode: "raw" }), "file-text", undefined, r);
    add("Resposta", "resp-preview", "Resposta: prévia (HTML, imagem, PDF)", () => responseCmd({ mode: "preview" }), "eye", undefined, r);
    add("Resposta", "resp-filter", "Filtrar o JSON da resposta", () => responseCmd({ focus: "filter" }), "funnel", undefined, r);
    add("Resposta", "resp-search", "Buscar no corpo da resposta", () => responseCmd({ focus: "search" }), "search", undefined, r);
    add("Resposta", "resp-save", "Salvar a resposta em arquivo", () => responseCmd({ save: true }), "save", undefined, r);
    add("Aparência", "layout", ui.layout === "columns" ? "Resposta embaixo da requisição" : "Resposta ao lado da requisição", () =>
      (ui.layout = ui.layout === "columns" ? "rows" : "columns"), ui.layout === "columns" ? "split-v" : "split-h");
    add("Requisição", "delete", "Apagar a requisição atual", () => tab?.path && store.deleteItem(tab.path, tab.name), "trash", undefined, !!tab?.path);

    const views: [string, string, string][] = [
      ["requests", "Requisições", "requests"],
      ["environments", "Ambientes", "environments"],
      ["runner", "Runner", "runner"],
      ["mock", "Mock server", "mock"],
      ["webhook", "Webhooks", "webhook"],
      ["monitors", "Monitors", "monitors"],
      ["history", "Histórico", "history"],
      ["settings", "Ajustes", "settings"],
    ];
    views.forEach(([v, label, icon], i) =>
      add("Ir para", `view-${v}`, label, () => (store.view = v as typeof store.view), icon, `Ctrl+${i + 1}`, ws),
    );
    add("Ir para", "open-quick", "Abrir requisição…", () => setTimeout(() => (store.palette = "requests")), "search", "Ctrl+P", ws);
    add("Ir para", "filter-tree", "Filtrar a árvore", () => {
      store.view = "requests";
      setTimeout(() => document.querySelector<HTMLInputElement>('[data-testid="tree-filter"]')?.focus());
    }, "funnel", "Ctrl+Shift+F", ws);

    if (ws) {
      add("Ambiente", "env-none", "Ambiente: nenhum", () => store.setEnvironment(null), "globe", undefined, store.activeEnv !== null);
      for (const e of store.environments)
        add("Ambiente", `env-${e}`, t("Ambiente: {nome}", { nome: e }), () => store.setEnvironment(e), "globe", undefined, store.activeEnv !== e);
    }

    add("Workspace", "cookies", "Ver cookies e rede", () => {
      store.view = "settings";
      store.settingsFocus = "network";
    }, "globe", undefined, ws);
    add("Workspace", "run-all", "Rodar todos os testes", () => store.runTarget(""), "play", undefined, ws);
    add("Workspace", "import", "Importar do Postman", () => {
      store.view = "settings";
      store.settingsFocus = "import";
    }, "import", undefined, ws);
    add("Workspace", "switch-ws", "Trocar de workspace", () => api.closeWorkspace(), "switch", undefined, ws);
    add("Workspace", "open-ws", "Abrir workspace…", async () => {
      const dir = await pickFolder(t("Abrir workspace (pasta com raven.yaml)"));
      if (dir) await store.openWorkspace(dir);
    }, "folder-open");

    const mockOn = !!store.mock?.running;
    add("Servidores", "mock", mockOn ? "Desligar o mock server" : "Ligar o mock server", () =>
      store.attempt(() => (mockOn ? api.stopMock() : api.startMock(null))), "mock", undefined, ws);
    const hookOn = !!store.webhook?.running;
    add("Servidores", "webhook", hookOn ? "Desligar os webhooks" : "Ligar os webhooks", () =>
      store.attempt(() => (hookOn ? api.stopWebhook() : api.startWebhook(null))), "webhook", undefined, ws);

    const mcp = store.mcp;
    add("IA", "assistant", assistant.open ? "Fechar o assistente" : "Abrir o assistente", () => assistant.toggle(), "robot", "Ctrl+Shift+I");
    add("Aparência", "setup", "Configurar o Raven (assistente de primeira execução)", () => setup.show(0), "wand");
    add("Aparência", "menu-bar", ui.menuBar ? "Ocultar a barra de menus" : "Mostrar a barra de menus", () => (ui.menuBar = !ui.menuBar), "list");
    add("Aparência", "accent", ui.accent === "system" ? "Usar o carmim do Raven" : "Usar a cor de destaque do sistema", () => (ui.accent = ui.accent === "system" ? "raven" : "system"), "sun");
    add("Ajuda", "check-update", "Procurar atualizações", () => updater.check(true), "refresh");
    add("Aparência", "quit", "Sair do Raven", () => api.quit(), "sign-out", shortcut("quit"));
    add("Aparência", "account", "Conta Google e sincronização", () => {
      store.view = "settings";
      store.settingsFocus = "account";
    }, "cloud-check");
    const undoable = assistant.lastUndo;
    if (undoable) add("IA", "assistant-undo", "Desfazer a última ação do assistente", () => assistant.undo(undoable.id), "undo");
    add("IA", "assistant-new", "Nova conversa com o assistente", () => {
      assistant.toggle(true);
      assistant.reset();
    }, "chat");
    add("IA", "ai-settings", "Configurar a IA (provedor e modelo)", () => {
      store.view = "settings";
      store.settingsFocus = "ai";
    }, "sparkle");
    add("IA", "mcp", mcp?.running ? "Desligar o controle por IA (MCP)" : "Ligar o controle por IA (MCP)", async () => {
      const m = await store.attempt(() => api.setMcp(!mcp?.running, mcp?.port ?? 7717));
      if (m) store.mcp = m;
    }, "robot");
    add("IA", "recording", store.recording ? "Desligar o modo gravação" : "Ligar o modo gravação", () =>
      store.attempt(() => api.setRecording(!store.recording)), "record");

    const themes: [typeof ui.theme, string, string][] = [
      ["dark", "Tema escuro", "moon"],
      ["light", "Tema claro", "sun"],
      ["contrast", "Tema de alto contraste", "eye"],
      ["system", "Tema do sistema", "monitor"],
    ];
    for (const [th, label, icon] of themes) add("Aparência", `theme-${th}`, label, () => (ui.theme = th), icon, undefined, ui.theme !== th);
    add("Aparência", "density", ui.density === "compact" ? "Densidade confortável" : "Densidade compacta", () =>
      (ui.density = ui.density === "compact" ? "comfortable" : "compact"), "list");
    add("Aparência", "zoom-in", "Aumentar o zoom", () => ui.zoomIn(), "plus", "Ctrl+=");
    add("Aparência", "zoom-out", "Diminuir o zoom", () => ui.zoomOut(), "x", "Ctrl+-");
    add("Aparência", "zoom-reset", "Zoom 100%", () => ui.zoomReset(), "arrows-out", "Ctrl+0", ui.zoom !== 1);
    return c;
  }

  function requests(): Item[] {
    return allRequests(store.tree).map((r) => ({
      id: `req:${r.path}`,
      group: "Requisições",
      label: r.name,
      detail: r.folder || undefined,
      method: r.method,
      run: () => store.openRequest(r.path),
    }));
  }

  const items = $derived.by(() => {
    const mode = store.palette;
    if (!mode) return [] as Item[];
    void store.tree;
    const pool = mode === "requests" ? requests() : [...commands(), ...requests()];
    if (!query.trim()) {
      if (mode === "requests") {
        const open = new Set(store.tabs.map((t) => t.path));
        return pool.sort((a, b) => Number(open.has(b.id.slice(4))) - Number(open.has(a.id.slice(4))));
      }
      const r = recent();
      // Junta cada grupo num bloco só, na ordem em que o grupo aparece pela primeira vez.
      const raw = pool.filter((i) => i.group !== "Requisições");
      const order = [...new Set(raw.map((i) => i.group))];
      const cmds = raw.map((i, n) => ({ i, n })).sort((a, b) => order.indexOf(a.i.group) - order.indexOf(b.i.group) || a.n - b.n).map((x) => x.i);
      const used = r.map((id) => cmds.find((i) => i.id === id)).filter(Boolean) as Item[];
      return [...used.map((i) => ({ ...i, group: "Usados recentemente" })), ...cmds.filter((i) => !r.includes(i.id))];
    }
    return pool
      .map((i) => ({ i, m: fuzzy(i.detail ? `${i.label} ${i.detail}` : i.label, query) ?? (i.method ? fuzzy(`${i.method} ${i.label}`, query) : null) }))
      .filter((x) => x.m)
      .sort((a, b) => b.m!.score - a.m!.score + (a.i.group === "Requisições" ? 0.5 : 0) - (b.i.group === "Requisições" ? 0.5 : 0))
      .slice(0, 60)
      .map((x) => x.i)
      .sort((a, b) => groupRank(a.group) - groupRank(b.group));
  });

  function groupRank(g: string) {
    return g === "Requisições" ? 1 : 0;
  }

  $effect(() => {
    if (store.palette) {
      query = "";
      selected = 0;
      tick().then(() => input?.focus());
    }
  });

  $effect(() => {
    void query;
    selected = 0;
  });

  $effect(() => {
    const el = list?.querySelector(`[data-index="${selected}"]`);
    el?.scrollIntoView({ block: "nearest" });
  });

  function choose(item: Item | undefined) {
    if (!item) return;
    store.palette = null;
    if (!item.id.startsWith("req:")) {
      const r = [item.id, ...recent().filter((x) => x !== item.id)].slice(0, 5);
      localStorage.setItem(RECENT_KEY, JSON.stringify(r));
    }
    item.run();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown") selected = Math.min(selected + 1, items.length - 1);
    else if (e.key === "ArrowUp") selected = Math.max(selected - 1, 0);
    else if (e.key === "PageDown") selected = Math.min(selected + 8, items.length - 1);
    else if (e.key === "PageUp") selected = Math.max(selected - 8, 0);
    else if (e.key === "Enter") choose(items[selected]);
    else if (e.key === "Escape") store.palette = null;
    else return;
    e.preventDefault();
  }
</script>

{#if store.palette}
  <div class="backdrop" role="presentation" onclick={() => (store.palette = null)}></div>
  <div class="palette" role="dialog" aria-label={t("Paleta de comandos")} data-testid="palette">
    <label class="search">
      <Icon name="search" size={17} />
      <input
        bind:this={input}
        bind:value={query}
        onkeydown={onKey}
        placeholder={store.palette === "requests" ? t("Abrir requisição pelo nome, pasta ou método") : t("Digite um comando ou o nome de uma requisição")}
        spellcheck="false"
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-activedescendant="palette-{selected}"
        data-testid="palette-input"
      />
    </label>
    <div class="list" id="palette-list" role="listbox" bind:this={list}>
      {#each items as item, i (item.id + item.group)}
        {#if i === 0 || items[i - 1].group !== item.group}
          <div class="group">{t(item.group)}</div>
        {/if}
        <button
          id="palette-{i}"
          role="option"
          aria-selected={i === selected}
          class:sel={i === selected}
          data-index={i}
          onmousemove={() => (selected = i)}
          onclick={() => choose(item)}
          data-testid="palette-item-{item.id}"
        >
          {#if item.method}
            <span class="method" style:color={methodColor(item.method)}>{item.method === "DELETE" ? "DEL" : item.method}</span>
          {:else}
            <span class="ic"><Icon name={item.icon ?? "command"} size={15} /></span>
          {/if}
          <span class="label"><Highlight text={item.label} {query} /></span>
          {#if item.detail}<span class="detail"><Highlight text={item.detail} {query} /></span>{/if}
          {#if item.shortcut}<span class="sc">{item.shortcut}</span>{/if}
        </button>
      {:else}
        <p class="none">{t("Nada encontrado para \"{busca}\".", { busca: query })}</p>
      {/each}
    </div>
    <div class="foot">
      <span><kbd>↑</kbd><kbd>↓</kbd> {t("mover")}</span>
      <span><kbd>Enter</kbd> {t("executar")}</span>
      <span><kbd>Esc</kbd> {t("fechar")}</span>
      <span class="spacer"></span>
      <span>{store.palette === "requests" ? t("Ctrl+K para comandos") : t("Ctrl+P só requisições")}</span>
    </div>
  </div>
{/if}

<style>
  /* Sem véu escuro (como no Spider): a camada só fecha a paleta no clique fora. */
  .backdrop {
    position: fixed;
    inset: 0;
    background: transparent;
    z-index: 55;
  }

  .palette {
    position: fixed;
    top: 72px;
    left: 50%;
    transform: translateX(-50%);
    width: min(580px, calc(100vw - 40px));
    max-height: calc(100vh - 112px);
    display: flex;
    flex-direction: column;
    padding: 8px;
    background: var(--window);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-large);
    box-shadow: var(--shadow-popup);
    z-index: 56;
    overflow: hidden;
    animation: drop 0.12s ease-out;
  }

  @keyframes drop {
    from {
      opacity: 0;
      transform: translateX(-50%) translateY(-6px);
    }
  }

  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 2px 6px 8px;
    border-bottom: 1px solid var(--border);
    color: var(--muted);
  }

  .search input {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0;
    border: 0;
    outline: none;
    background: none;
    font-size: 15px;
    color: var(--text);
  }

  .search input::placeholder {
    color: var(--faint);
  }

  .list {
    flex: 1;
    max-height: 420px;
    overflow: auto;
    padding-top: 4px;
  }

  .group {
    padding: 8px 8px 4px;
    font-size: 10.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--faint);
  }

  button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    height: calc(var(--row-h) + 4px);
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    font-size: 13.5px;
    text-align: left;
  }

  button.sel {
    background: var(--selection-bg);
    color: var(--selection-fg);
  }

  button.sel .ic,
  button.sel .detail,
  button.sel .sc {
    color: inherit;
    opacity: 0.8;
  }

  .ic {
    display: inline-flex;
    color: var(--muted);
  }

  .method {
    width: 34px;
    font-family: var(--mono);
    font-size: 9.5px;
    font-weight: 600;
    flex: none;
  }

  .label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .detail {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .label + .sc {
    margin-left: auto;
  }

  .sc {
    flex: none;
    font-size: 12px;
    color: var(--muted);
  }

  .none {
    margin: 0;
    padding: 14px 8px;
    color: var(--muted);
  }

  .foot {
    display: flex;
    gap: 14px;
    align-items: center;
    margin-top: 4px;
    padding: 8px 6px 0;
    border-top: 1px solid var(--border);
    font-size: 11.5px;
    color: var(--faint);
  }

  .foot kbd {
    margin-right: 3px;
  }

  .spacer {
    flex: 1;
  }

  @media (prefers-reduced-motion: reduce) {
    .palette {
      animation: none;
    }
  }
</style>
