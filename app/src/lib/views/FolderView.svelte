<script lang="ts">
  import CodeEditor from "$lib/components/CodeEditor.svelte";
  import KeyValueEditor from "$lib/components/KeyValueEditor.svelte";
  import { store } from "$lib/store.svelte";
  import { api } from "$lib/api";
  import { recordFrom, rowsFrom } from "$lib/format";
  import type { FolderConfig, Row } from "$lib/types";

  let cfg = $state<FolderConfig | null>(null);
  let variables = $state<Row[]>([]);
  let headers = $state<Row[]>([]);
  let pre = $state("");
  let post = $state("");
  let saved = $state("");

  function build(): FolderConfig {
    const out: FolderConfig = { ...(cfg ?? {}) };
    out.variables = recordFrom(variables);
    out.headers = recordFrom(headers);
    out.scripts = pre.trim() || post.trim() ? { pre: pre.trim() ? pre : undefined, post: post.trim() ? post : undefined } : null;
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
      saved = JSON.stringify(build());
    }, (e) => store.toast("error", String(e)));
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
    <button class="btn" onclick={() => store.runTarget(store.folderPath)} data-testid="folder-run">Rodar testes</button>
    <button class="btn primary" disabled={!dirty} onclick={save} data-testid="folder-save">Salvar</button>
  </header>
  <div class="body">
    <p class="hint">Tudo aqui vale para as requisições desta pasta e das subpastas. A requisição pode sobrescrever.</p>
    <h3>Variáveis</h3>
    <KeyValueEditor bind:rows={variables} testid="folder-var" />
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

  .code {
    display: flex;
    height: 140px;
    margin-top: 8px;
  }
</style>
