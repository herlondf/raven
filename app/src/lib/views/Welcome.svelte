<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import Highlight from "$lib/components/Highlight.svelte";
  import { store } from "$lib/store.svelte";
  import { api, pickFolder, pickImport } from "$lib/api";
  import { baseName } from "$lib/format";
  import { fuzzy } from "$lib/match";
  import { createSample } from "$lib/sample";
  import { t } from "$lib/i18n.svelte";

  let query = $state("");

  const recent = $derived(
    store.recent
      .map((path) => ({ path, m: query ? fuzzy(path, query) : { score: 0, hits: [] } }))
      .filter((r) => r.m)
      .sort((a, b) => b.m!.score - a.m!.score),
  );

  async function open() {
    const dir = await pickFolder(t("Abrir workspace (pasta com raven.yaml)"));
    if (dir) await store.openWorkspace(dir);
  }

  /** Pede a pasta e o nome e cria o workspace. Devolve se deu certo. */
  async function newWorkspace(title: string, suggested?: string): Promise<boolean> {
    const dir = await pickFolder(title);
    if (!dir) return false;
    const name = await store.ask(t("Nome do workspace"), suggested ?? baseName(dir), t("Criar"));
    if (!name) return false;
    await store.createWorkspace(dir, name);
    return !!store.workspace;
  }

  async function create() {
    await newWorkspace(t("Pasta do novo workspace"));
  }

  async function importAny() {
    const file = await pickImport(t("Importar: Postman, OpenAPI, Insomnia ou HAR"));
    if (!file) return;
    const name = baseName(file).replace(/\.(postman_collection|postman_environment|openapi|swagger)?\.(json|ya?ml|har)$/i, "");
    if (!(await newWorkspace(t("Pasta do workspace que vai receber a importação"), name))) return;
    await store.importInto(file);
  }

  async function sample() {
    if (!(await newWorkspace(t("Pasta para o workspace de exemplo"), t("Exemplo")))) return;
    await store.attempt(async () => {
      const env = await createSample();
      await store.setEnvironment(env);
    }, t("Workspace de exemplo pronto. Abra “Listar posts” e envie."));
  }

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
    { id: "open", icon: "folder-open", title: "Abrir workspace", desc: "Uma pasta com raven.yaml", run: open },
    { id: "create", icon: "folder-plus", title: "Criar workspace", desc: "Collections em YAML, prontas para o git", run: create },
    { id: "import", icon: "import", title: "Importar", desc: "Postman, OpenAPI, Insomnia, Bruno, HAR", run: importAny },
    { id: "scratch", icon: "lightning", title: "Requisição avulsa", desc: "Teste rápido, sem salvar nada", run: () => store.newScratch() },
  ];
</script>

<div class="welcome" data-testid="welcome">
  <div class="box">
    <header>
      <img src="/favicon.svg" alt="" class="logo" />
      <div>
        <h1>Raven</h1>
        <p class="tag">{t("Cliente de API. Sem conta, sem nuvem, sem propaganda. Suas collections são arquivos.")}</p>
      </div>
    </header>

    <div class="actions">
      {#each actions as a (a.id)}
        <button class="action card" class:primary={a.id === "open"} onclick={a.run} data-testid="welcome-{a.id}">
          <span class="a-icon"><Icon name={a.icon} size={22} /></span>
          <span class="a-title">{t(a.title)}</span>
          <span class="a-desc">{t(a.desc)}</span>
        </button>
      {/each}
    </div>

    <section class="recent">
      <div class="r-head">
        <h2>{t("Recentes")}</h2>
        {#if store.recent.length > 4}
          <label class="search">
            <Icon name="search" size={14} />
            <input bind:value={query} placeholder={t("Buscar workspace")} spellcheck="false" data-testid="recent-search" />
          </label>
        {/if}
      </div>
      {#if store.recent.length}
        <ul data-testid="recent-list">
          {#each recent as { path } (path)}
            <li>
              <button class="ws" onclick={() => store.openWorkspace(path)} data-testid="recent-{baseName(path)}">
                <span class="avatar">{initials(baseName(path))}</span>
                <span class="ws-text">
                  <strong><Highlight text={baseName(path)} {query} /></strong>
                  <span class="ws-path" data-sensitive>{parent(path)}</span>
                </span>
                <span class="go"><Icon name="caret-right" size={14} /></span>
              </button>
              <button class="icon forget" title={t("Tirar da lista (não apaga a pasta)")} aria-label={t("Tirar da lista")} onclick={() => forget(path)}><Icon name="x" size={14} /></button>
            </li>
          {:else}
            <li class="none">{t("Nenhum workspace com “{busca}”.", { busca: query })}</li>
          {/each}
        </ul>
      {:else}
        <div class="empty-recent">
          <p>{t("Nenhum workspace aberto ainda.")}</p>
          <button class="btn" onclick={sample} data-testid="welcome-sample"><Icon name="sparkle" size={15} />{t("Criar um workspace de exemplo")}</button>
        </div>
      {/if}
    </section>

    <footer>
      <span><kbd>Ctrl</kbd> <kbd>K</kbd> {t("comandos")}</span>
      <span><kbd>Ctrl</kbd> <kbd>T</kbd> {t("requisição avulsa")}</span>
      {#if store.recent.length}<button class="link" onclick={sample}>{t("criar workspace de exemplo")}</button>{/if}
    </footer>
  </div>
</div>

<style>
  .welcome {
    height: 100%;
    overflow: auto;
    display: grid;
    place-items: center;
    padding: 32px 24px;
    background:
      radial-gradient(1200px 500px at 50% -10%, color-mix(in srgb, var(--accent) 9%, transparent), transparent 70%),
      var(--bg);
  }

  .box {
    width: min(720px, 100%);
  }

  header {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 28px;
  }

  .logo {
    width: 56px;
    height: 56px;
    filter: drop-shadow(0 6px 18px color-mix(in srgb, var(--accent) 35%, transparent));
  }

  h1 {
    font-size: 34px;
    margin: 0;
    letter-spacing: -0.02em;
    line-height: 1.1;
  }

  .tag {
    color: var(--muted);
    margin: 4px 0 0;
  }

  .actions {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 10px;
  }

  .action {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 14px;
    text-align: left;
    border: 1px solid var(--border);
    border-radius: var(--radius-large);
    background: var(--surface);
    transition:
      border-color 0.12s,
      transform 0.12s,
      background 0.12s;
  }

  .action:hover {
    border-color: var(--border-strong);
    background: var(--surface-2);
    transform: translateY(-1px);
  }

  .action:focus-visible {
    outline: none;
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .a-icon {
    display: inline-grid;
    place-items: center;
    width: 36px;
    height: 36px;
    margin-bottom: 6px;
    border-radius: 9px;
    background: var(--surface-3);
    color: var(--muted);
  }

  .action.primary .a-icon {
    background: var(--accent);
    color: #fff;
  }

  .a-title {
    font-weight: 600;
  }

  .a-desc {
    font-size: 12px;
    color: var(--faint);
  }

  .recent {
    margin-top: 30px;
  }

  .r-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 8px;
  }

  h2 {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--faint);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin: 0;
  }

  .search {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--faint);
  }

  .search:focus-within {
    border-color: var(--accent);
  }

  .search input {
    border: 0;
    outline: none;
    background: none;
    color: var(--text);
    width: 180px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 6px;
  }

  li {
    position: relative;
  }

  .ws {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 36px 9px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-large);
    background: var(--surface);
    text-align: left;
    min-width: 0;
  }

  .ws:hover {
    background: var(--surface-2);
    border-color: var(--border-strong);
  }

  .avatar {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    background: var(--accent-soft);
    color: var(--accent-fg);
    font-weight: 700;
    font-size: 12.5px;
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
    font-size: 11.5px;
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .go {
    display: inline-flex;
    color: var(--faint);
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

  li:hover .go {
    visibility: hidden;
  }

  .none {
    color: var(--faint);
    padding: 8px 2px;
  }

  .empty-recent {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 16px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-large);
    color: var(--muted);
  }

  .empty-recent p {
    margin: 0;
  }

  footer {
    display: flex;
    gap: 18px;
    align-items: center;
    margin-top: 26px;
    color: var(--faint);
    font-size: 12px;
  }

  .link {
    margin-left: auto;
    border: 0;
    background: none;
    color: var(--accent-fg);
    font-size: 12px;
    padding: 0;
  }

  .link:hover {
    text-decoration: underline;
  }
</style>
