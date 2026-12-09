<script lang="ts">
  // Documentação gerada de uma pasta (ou do workspace): índice ao lado e a página.
  import Icon from "$lib/components/Icon.svelte";
  import { store } from "$lib/store.svelte";
  import { api, saveDialog } from "$lib/api";
  import { methodColor } from "$lib/format";
  import { t } from "$lib/i18n.svelte";
  import type { DocsPage } from "$lib/types";

  let page = $state<DocsPage | null>(null);
  let error = $state("");
  let body = $state<HTMLElement | null>(null);
  let current = $state("");

  $effect(() => {
    const target = store.docsTarget;
    void store.treeVersion;
    api.docsPage(target).then(
      (p) => ((page = p), (error = "")),
      (e) => ((page = null), (error = String(e))),
    );
  });

  function go(id: string) {
    current = id;
    body?.querySelector(`#${CSS.escape(id)}`)?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  /** Clique num título de requisição abre ela. */
  function onClick(e: MouseEvent) {
    const el = e.target as HTMLElement;
    const a = el.closest("a");
    if (a) {
      e.preventDefault();
      const href = a.getAttribute("href") ?? "";
      if (href.startsWith("#")) go(href.slice(1));
      else if (href) navigator.clipboard.writeText(href).then(() => store.toast("info", t("Link copiado: {href}", { href })));
      return;
    }
    const h = el.closest("h2, h3, h4, h5, h6");
    const item = page?.toc.find((x) => x.id === h?.id && x.method);
    if (item) {
      const path = pathOf(item.id);
      if (path) store.openRequest(path, false);
    }
  }

  /** "r-loja-api-produtos-buscar-produto" → caminho na árvore (procura pelo id). */
  function pathOf(id: string): string | null {
    const want = id.slice(2);
    const walk = (nodes: typeof store.tree): string | null => {
      for (const n of nodes) {
        if (n.kind === "request" && n.path.replace(/\.yaml$/, "").replace(/[^a-zA-Z0-9]/g, "-").toLowerCase() === want) return n.path;
        if (n.kind === "folder") {
          const p = walk(n.children);
          if (p) return p;
        }
      }
      return null;
    };
    return walk(store.tree);
  }

  async function exportAs(ext: "html" | "md") {
    const base = (store.docsTarget.split("/").pop() || store.workspace?.name || "api").replace(/[^\w.-]+/g, "-");
    const file = await saveDialog({
      title: t("Exportar documentação"),
      defaultPath: `${base}.docs.${ext}`,
      filters: [ext === "html" ? { name: t("Página HTML"), extensions: ["html"] } : { name: "Markdown", extensions: ["md"] }],
    });
    if (!file) return;
    await store.attempt(() => api.exportDocs(store.docsTarget, file), t("Documentação salva em {file}", { file }));
  }
</script>

<div class="view" data-testid="docs-view">
  <header class="view-head">
    <Icon name="book" size={18} />
    <h2>{page?.title ?? t("Documentação")}</h2>
    <span class="muted">{store.docsTarget ? t("pasta {name}", { name: store.docsTarget }) : t("workspace inteiro")}</span>
    <span class="spacer"></span>
    {#if store.docsTarget}
      <button class="btn ghost" onclick={() => (store.docsTarget = "")} data-testid="docs-all">{t("Ver tudo")}</button>
    {/if}
    <button class="btn" onclick={() => exportAs("md")} data-testid="docs-export-md"><Icon name="export" size={14} />Markdown…</button>
    <button class="btn primary" onclick={() => exportAs("html")} data-testid="docs-export-html"><Icon name="export" size={14} />{t("Página HTML…")}</button>
  </header>
  {#if error}
    <p class="err">{error}</p>
  {:else if page}
    <div class="layout">
      <nav class="toc" aria-label={t("Índice")}>
        {#each page.toc as e (e.id)}
          <button class:req={!!e.method} class:cur={current === e.id} style:padding-left="{10 + e.depth * 14}px" onclick={() => go(e.id)} title={e.title}>
            {#if e.method}<b class="m" style:color={methodColor(e.method)}>{e.method === "DELETE" ? "DEL" : e.method}</b>{:else}<Icon name="folder" size={13} />{/if}
            <span>{e.title}</span>
          </button>
        {:else}
          <p class="muted small">{t("Sem requisições.")}</p>
        {/each}
      </nav>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
      <article class="doc" bind:this={body} onclick={onClick} data-testid="docs-body" data-sensitive>{@html page.html}</article>
    </div>
  {/if}
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }

  .view-head :global(svg) {
    color: var(--muted);
  }

  .err {
    margin: 16px;
    color: var(--danger);
  }

  .layout {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 250px minmax(0, 1fr);
    border-top: 1px solid var(--border);
  }

  .toc {
    overflow: auto;
    padding: 10px 6px;
    border-right: 1px solid var(--border);
  }

  .toc button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 4px 8px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    white-space: nowrap;
  }

  .toc button.req {
    font-weight: 400;
  }

  .toc button span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .toc button:hover,
  .toc button.cur {
    background: var(--surface);
  }

  .m {
    flex: none;
    width: 32px;
    font: 700 10px var(--mono);
  }

  .small {
    font-size: 12.5px;
    padding: 0 10px;
  }

  .doc {
    overflow: auto;
    padding: 8px 36px 48px;
    font-size: 14px;
    line-height: 1.65;
    max-width: 920px;
  }

  .doc :global(h1) {
    font-size: 24px;
    margin: 16px 0 10px;
  }

  .doc :global(h2) {
    font-size: 18px;
    margin: 30px 0 10px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--border);
  }

  .doc :global(h3),
  .doc :global(h4),
  .doc :global(h5),
  .doc :global(h6) {
    font-size: 15.5px;
    margin: 28px 0 8px;
    cursor: pointer;
  }

  .doc :global(:is(h3, h4, h5, h6):hover) {
    color: var(--accent);
  }

  .doc :global(:is(h2, h3, h4, h5, h6) code) {
    font-size: 11.5px;
    font-weight: 600;
    margin-right: 4px;
  }

  .doc :global(.m-get code) {
    color: var(--get);
  }

  .doc :global(.m-post code) {
    color: var(--post);
  }

  .doc :global(.m-put code) {
    color: var(--put);
  }

  .doc :global(.m-patch code) {
    color: var(--patch);
  }

  .doc :global(.m-delete code) {
    color: var(--delete);
  }

  .doc :global(p) {
    margin: 0 0 10px;
  }

  .doc :global(code) {
    font-family: var(--mono);
    font-size: 12.5px;
    background: var(--surface);
    border: 1px solid var(--border);
    padding: 0 5px;
    border-radius: 4px;
  }

  .doc :global(pre) {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 10px 12px;
    overflow: auto;
  }

  .doc :global(pre code) {
    border: 0;
    padding: 0;
    background: none;
  }

  .doc :global(table) {
    border-collapse: collapse;
    margin: 6px 0 14px;
    font-size: 13px;
  }

  .doc :global(th),
  .doc :global(td) {
    border: 1px solid var(--border);
    padding: 4px 10px;
    text-align: left;
    vertical-align: top;
  }

  .doc :global(th) {
    background: var(--surface);
  }

  .doc :global(blockquote) {
    margin: 0 0 10px;
    padding: 2px 12px;
    border-left: 3px solid var(--border-strong);
    color: var(--muted);
  }

  .doc :global(a) {
    color: var(--accent);
  }
</style>
