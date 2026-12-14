<script lang="ts">
  // Tela inicial (sem workspace), no jeito da do Spider: título e frase na mesma linha,
  // quatro atalhos lado a lado, filtro e a lista de recentes alinhados à esquerda.
  import Icon from "$lib/components/Icon.svelte";
  import Highlight from "$lib/components/Highlight.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { baseName } from "$lib/format";
  import { fuzzy } from "$lib/match";
  import { create, importAny, sample } from "$lib/workspace-actions";
  import { t } from "$lib/i18n.svelte";
  import { settingsWin } from "$lib/settings-window.svelte";

  import type { RavenHome } from "$lib/types";
  import { listen } from "@tauri-apps/api/event";

  let query = $state("");
  let home = $state<RavenHome | null>(null);

  // Relê a pasta do Raven quando a lista de recentes muda (workspace criado, importado…).
  $effect(() => {
    void store.recent;
    api.ravenHome().then((h) => (home = h)).catch(() => {});
  });
  // Workspace que chegou pela sincronização com o Google.
  $effect(() => {
    const off = listen("workspaces-changed", () => api.ravenHome().then((h) => (home = h)).catch(() => {}));
    return () => void off.then((f) => f());
  });

  /** Os recentes primeiro; depois os outros da pasta do Raven, em ordem alfabética. */
  const all = $derived.by(() => {
    const seen = new Set<string>();
    const out: { path: string; name: string; recent: boolean }[] = [];
    const names = new Map((home?.workspaces ?? []).map((w) => [w.path, w.name]));
    for (const path of store.recent) {
      if (seen.has(path)) continue;
      seen.add(path);
      out.push({ path, name: names.get(path) ?? baseName(path), recent: true });
    }
    for (const w of home?.workspaces ?? []) {
      if (seen.has(w.path)) continue;
      seen.add(w.path);
      out.push({ ...w, recent: false });
    }
    return out;
  });

  const list = $derived(
    all
      .map((w) => ({ ...w, m: query ? fuzzy(w.name + " " + w.path, query) : { score: 0, hits: [] } }))
      .filter((r) => r.m)
      .sort((a, b) => (query ? b.m!.score - a.m!.score : 0)),
  );

  const inHome = (path: string) => !!home && parent(path) === parent(home.path + "/x");

  async function forget(path: string) {
    store.recent = await api.forgetWorkspace(path);
  }

  function initials(name: string) {
    return name.replace(/[^\p{L}\p{N} ]/gu, " ").trim().split(/\s+/).slice(0, 2).map((w) => w[0]?.toUpperCase()).join("") || "?";
  }

  function parent(path: string) {
    return path.replace(/[\\/][^\\/]+[\\/]?$/, "").replace(/^\/(home|Users)\/[^/]+/, "~");
  }

  // Textos em português aqui; traduzidos na hora de desenhar com t().
  const actions = [
    { id: "create", icon: "folder-plus", title: "Criar workspace", desc: "Só o nome: fica na pasta do Raven", run: create },
    { id: "import", icon: "import", title: "Importar", desc: "Postman (até o zip da conta), OpenAPI, Insomnia, Bruno, HAR", run: importAny },
    { id: "scratch", icon: "lightning", title: "Requisição avulsa", desc: "Teste rápido, sem salvar nada", run: () => store.newScratch() },
  ];
</script>

<div class="welcome" data-testid="welcome">
  <header>
    <h1>Raven</h1>
    <p class="tag">{t("Cliente de API. Sem conta, sem nuvem, sem propaganda. Suas collections são arquivos.")}</p>
  </header>

  <div class="actions">
    {#each actions as a (a.id)}
      <button class="action" onclick={a.run} data-testid="welcome-{a.id}">
        <span class="a-icon"><Icon name={a.icon} size={18} /></span>
        <span class="a-text">
          <span class="a-title">{t(a.title)}</span>
          <span class="a-desc">{t(a.desc)}</span>
        </span>
      </button>
    {/each}
  </div>

  <section class="recent">
    <div class="r-head">
      <h2>{t("Workspaces")}</h2>
      {#if all.length}
        <label class="search">
          <Icon name="search" size={14} />
          <input bind:value={query} placeholder={t("Filtrar workspaces")} spellcheck="false" data-testid="recent-search" />
        </label>
      {/if}
      <span class="spacer"></span>
      {#if home}
        <button class="btn ghost home" title={t("Trocar nos Ajustes › Geral")} onclick={() => settingsWin.show("general")} data-testid="raven-home">
          <Icon name="folder" size={14} /><span data-sensitive>{parent(home.path + "/x")}</span>
        </button>
      {/if}
      {#if all.length}
        <button class="btn ghost" onclick={sample}><Icon name="sparkle" size={14} />{t("Criar workspace de exemplo")}</button>
      {/if}
    </div>
    {#if all.length}
      <ul data-testid="recent-list">
        {#each list as w (w.path)}
          <li>
            <button class="ws" onclick={() => store.openWorkspace(w.path)} data-testid="recent-{baseName(w.path)}">
              <span class="avatar">{initials(w.name)}</span>
              <span class="ws-text">
                <strong><Highlight text={w.name} {query} /></strong>
                <span class="ws-path" data-sensitive>{inHome(w.path) ? t("Pasta do Raven") : parent(w.path)}</span>
              </span>
            </button>
            {#if w.recent && !inHome(w.path)}
              <button class="icon forget" title={t("Tirar da lista (não apaga a pasta)")} aria-label={t("Tirar da lista")} onclick={() => forget(w.path)}><Icon name="x" size={14} /></button>
            {/if}
          </li>
        {:else}
          <li class="none">{t("Nenhum workspace com “{busca}”.", { busca: query })}</li>
        {/each}
      </ul>
    {:else}
      <div class="empty-recent">
        <span class="e-icon"><Icon name="folder-open" size={26} /></span>
        <strong>{t("Nenhum workspace ainda")}</strong>
        <p>{t("Crie um workspace, importe do Postman ou comece pelo exemplo. Eles ficam na pasta do Raven.")}</p>
        <button class="btn" onclick={sample} data-testid="welcome-sample"><Icon name="sparkle" size={15} />{t("Criar um workspace de exemplo")}</button>
      </div>
    {/if}
  </section>
</div>

<style>
  .welcome {
    height: 100%;
    overflow: auto;
    padding: 24px;
    background: var(--bg);
  }

  header {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 6px 12px;
    margin-bottom: 18px;
  }

  h1 {
    font-size: 26px;
    font-weight: 600;
    margin: 0;
    letter-spacing: -0.01em;
    line-height: 1.2;
  }

  .tag {
    color: var(--muted);
    margin: 0;
  }

  .actions {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
    max-width: 1100px;
  }

  .action {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 12px;
    text-align: left;
    border: 1px solid transparent;
    border-radius: var(--radius-large);
    background: var(--faint-bg);
    color: var(--text);
  }

  .action:hover {
    border-color: var(--border-strong);
  }

  .action:active {
    background: var(--btn);
  }

  .a-icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent-fg);
  }

  .a-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .a-title {
    font-weight: 600;
  }

  .a-desc {
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .recent {
    margin-top: 24px;
    max-width: 1100px;
  }

  .r-head {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
  }

  h2 {
    font-size: 13px;
    font-weight: 600;
    margin: 0;
  }

  .spacer {
    flex: 1;
  }

  .search {
    display: flex;
    align-items: center;
    gap: 6px;
    height: var(--control-h);
    width: 260px;
    padding: 0 8px;
    border: 1px solid var(--field-border, transparent);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--faint);
  }

  .search:hover {
    border-color: var(--border-strong);
  }

  .search:focus-within {
    border-color: var(--accent);
  }

  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: none;
    color: var(--text);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 4px 8px;
  }

  li {
    position: relative;
  }

  .ws {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 36px 6px 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--text);
    text-align: left;
    min-width: 0;
  }

  .ws:hover {
    background: var(--btn);
  }

  .avatar {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius);
    background: var(--selection-bg);
    color: var(--selection-fg);
    font-weight: 600;
    font-size: 12px;
  }

  .ws-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .ws-text strong {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ws-path {
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .forget {
    position: absolute;
    right: 6px;
    top: 50%;
    transform: translateY(-50%);
    opacity: 0;
  }

  li:hover .forget,
  .forget:focus-visible {
    opacity: 1;
  }

  .none {
    color: var(--muted);
    padding: 8px 2px;
  }

  /* Lista vazia: a caixa tracejada (só aqui, como no Spider). */
  .empty-recent {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 6px;
    padding: 28px 16px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-large);
    color: var(--muted);
  }

  .e-icon {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    margin-bottom: 6px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent-fg);
  }

  .empty-recent strong {
    font-size: 17px;
    font-weight: 600;
    color: var(--text);
  }

  .empty-recent p {
    margin: 0 0 8px;
  }
  .home span {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
