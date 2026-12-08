<script lang="ts">
  import CodeEditor from "$lib/components/CodeEditor.svelte";
  import KeyValueEditor from "$lib/components/KeyValueEditor.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { recordFrom, rowsFrom } from "$lib/format";
  import AuthEditor from "$lib/components/AuthEditor.svelte";
  import MarkdownEditor from "$lib/components/MarkdownEditor.svelte";
  import type { Auth, FolderConfig, Row } from "$lib/types";

  let cfg = $state<FolderConfig | null>(null);
  let variables = $state<Row[]>([]);
  let headers = $state<Row[]>([]);
  let pre = $state("");
  let post = $state("");
  let auth = $state<Auth | null>(null);
  let inheritedAuth = $state<{ auth: Auth; from: string } | null>(null);
  let saved = $state("");
  let docs = $state("");
  let docsKey = $state(0);

  function build(): FolderConfig {
    const out: FolderConfig = { ...(cfg ?? {}) };
    out.variables = recordFrom(variables);
    out.headers = recordFrom(headers);
    out.scripts = pre.trim() || post.trim() ? { pre: pre.trim() ? pre : undefined, post: post.trim() ? post : undefined } : null;
    out.auth = auth && auth.type !== "inherit" ? JSON.parse(JSON.stringify(auth)) : null;
    out.docs = docs.trim() ? docs : null;
    return out;
  }
  const dirty = $derived(cfg !== null && JSON.stringify(build()) !== saved);

  $effect(() => {
    const path = store.folderPath;
    api.folderConfig(path).then((c) => {
      cfg = c;
      variables = rowsFrom(c.variables);
      headers = rowsFrom(c.headers);
      pre = c.scripts?.pre ?? "";
      post = c.scripts?.post ?? "";
      auth = c.auth ? JSON.parse(JSON.stringify(c.auth)) : null;
      docs = c.docs ?? "";
      docsKey++;
      saved = JSON.stringify(build());
    }, (e) => store.toast("error", String(e)));
    // A pasta "a/b" herda de "a" (e da raiz): mesma regra de uma requisição em "a/".
    api.inheritedAuth(path).then((a) => (inheritedAuth = a), () => (inheritedAuth = null));
  });

  async function save() {
    const c = build();
    const ok = await store.attempt(() => api.saveFolderConfig(store.folderPath, c), "Pasta salva");
    if (ok !== undefined) saved = JSON.stringify(c);
  }
</script>

<div class="view" data-testid="folder-view">
  <header class="view-head">
    <h2>{cfg?.name ?? store.folderPath}</h2>
    <span class="muted mono" data-sensitive>collections/{store.folderPath}/_folder.yaml</span>
    <span class="spacer"></span>
    <button class="btn ghost" onclick={() => store.showDocs(store.folderPath)} data-testid="folder-docs">Ver documentação</button>
    <button class="btn" onclick={() => store.runTarget(store.folderPath)} data-testid="folder-run">Rodar testes</button>
    <button class="btn primary" disabled={!dirty} onclick={save} data-testid="folder-save">Salvar</button>
  </header>
  <div class="body">
    <p class="hint">Tudo aqui vale para as requisições desta pasta e das subpastas. A requisição pode sobrescrever.</p>
    <h3>Documentação</h3>
    <div class="docs">
      {#key docsKey}
        <MarkdownEditor bind:value={docs} testid="folder-docs" minHeight="120px" />
      {/key}
    </div>
    <h3>Variáveis</h3>
    <KeyValueEditor bind:rows={variables} testid="folder-var" />
    <h3>Autenticação</h3>
    <div data-sensitive><AuthEditor bind:auth inherited={inheritedAuth} scope="folder" /></div>
    <h3>Headers</h3>
    <KeyValueEditor bind:rows={headers} testid="folder-header" />
    <h3>Script antes de cada requisição</h3>
    <div class="code"><CodeEditor bind:value={pre} language="javascript" testid="folder-pre" minHeight="100px" /></div>
    <h3>Script depois de cada requisição</h3>
    <div class="code"><CodeEditor bind:value={post} language="javascript" testid="folder-post" minHeight="100px" /></div>
  </div>
</div>

<style>
  .body {
    overflow: auto;
    padding: 0 16px 24px;
  }

  h3 {
    font-size: 13px;
    margin: 18px 0 0;
    color: var(--muted);
    font-weight: 600;
  }

  .docs {
    display: flex;
    max-height: 340px;
    min-height: 150px;
  }

  .code {
    display: flex;
    height: 140px;
    margin-top: 8px;
  }
</style>
