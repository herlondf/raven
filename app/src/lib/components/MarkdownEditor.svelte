<script lang="ts">
  // Markdown com "Editar" e "Ver". A prévia vem do mesmo renderizador da página
  // gerada (Rust), que escapa HTML cru.
  import CodeEditor from "./CodeEditor.svelte";
  import Icon from "./Icon.svelte";
  import { api } from "$lib/api";
  import { store } from "$lib/store.svelte";
  import { t } from "$lib/i18n.svelte";

  let {
    value = $bindable(""),
    // Sem placeholder: usa o padrão, traduzido na hora de mostrar.
    placeholder,
    testid = "docs",
    minHeight = "160px",
  }: { value?: string; placeholder?: string; testid?: string; minHeight?: string } = $props();

  // Com texto abre lendo; vazio abre escrevendo.
  let mode = $state<"edit" | "view">(value.trim() ? "view" : "edit");
  let html = $state("");
  let timer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const v = value;
    if (mode !== "view") return;
    clearTimeout(timer);
    timer = setTimeout(() => api.renderMarkdown(v).then((h) => (html = h)), 60);
  });

  /** Link não navega dentro do app: copia o endereço. */
  function onClick(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href") ?? "";
    if (href && href !== "#") navigator.clipboard.writeText(href).then(() => store.toast("info", t("Link copiado: {href}", { href })));
  }
</script>

<div class="md">
  <div class="bar">
    <div class="segmented" role="radiogroup" aria-label={t("Modo")}>
      <button type="button" role="radio" aria-checked={mode === "edit"} onclick={() => (mode = "edit")} data-testid="{testid}-edit"><Icon name="pencil" size={13} />{t("Editar")}</button>
      <button type="button" role="radio" aria-checked={mode === "view"} onclick={() => (mode = "view")} data-testid="{testid}-view"><Icon name="eye" size={13} />{t("Ver")}</button>
    </div>
    <span class="hint inline">{t("Markdown. Vai para a documentação gerada.")}</span>
  </div>
  {#if mode === "edit"}
    <div class="editor" style:min-height={minHeight}>
      <CodeEditor bind:value placeholder={placeholder ?? t("Escreva em Markdown: **negrito**, `código`, listas, tabelas, links…")} language="text" testid="{testid}-input" />
    </div>
  {:else if value.trim()}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <article class="prose" onclick={onClick} data-testid="{testid}-preview">{@html html}</article>
  {:else}
    <p class="empty">{t("Sem documentação.")} <button class="link" onclick={() => (mode = "edit")}>{t("Escrever")}</button></p>
  {/if}
</div>

<style>
  .md {
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 1;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0;
  }

  .segmented button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .hint.inline {
    font-size: 12px;
    color: var(--faint);
  }

  .editor {
    flex: 1;
    display: flex;
    min-height: 0;
  }

  .empty {
    color: var(--muted);
    font-size: 13px;
  }

  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }

  .prose {
    overflow: auto;
    font-size: 13.5px;
    line-height: 1.6;
    padding: 2px 2px 16px;
  }

  .prose :global(h1),
  .prose :global(h2),
  .prose :global(h3),
  .prose :global(h4) {
    margin: 14px 0 6px;
    line-height: 1.3;
  }

  .prose :global(h1) {
    font-size: 19px;
  }

  .prose :global(h2) {
    font-size: 16.5px;
  }

  .prose :global(h3),
  .prose :global(h4) {
    font-size: 14.5px;
  }

  .prose :global(p) {
    margin: 0 0 10px;
  }

  .prose :global(code) {
    font-family: var(--mono);
    font-size: 12.5px;
    background: var(--surface);
    border: 1px solid var(--border);
    padding: 0 4px;
    border-radius: 4px;
  }

  .prose :global(pre) {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 10px 12px;
    overflow: auto;
  }

  .prose :global(pre code) {
    border: 0;
    padding: 0;
    background: none;
  }

  .prose :global(table) {
    border-collapse: collapse;
    margin: 6px 0 12px;
    font-size: 12.5px;
  }

  .prose :global(th),
  .prose :global(td) {
    border: 1px solid var(--border);
    padding: 4px 8px;
    text-align: left;
  }

  .prose :global(th) {
    background: var(--surface);
  }

  .prose :global(blockquote) {
    margin: 0 0 10px;
    padding: 2px 12px;
    border-left: 3px solid var(--border-strong);
    color: var(--muted);
  }

  .prose :global(a) {
    color: var(--accent);
  }

  .prose :global(ul),
  .prose :global(ol) {
    padding-left: 22px;
    margin: 0 0 10px;
  }
</style>
